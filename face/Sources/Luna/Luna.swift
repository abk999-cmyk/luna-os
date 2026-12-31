// What the face knows. It only follows events from the core; it decides nothing about the
// world, only how much of the screen an answer needs and when to step back.

import AppKit
import Observation

struct Row: Identifiable, Equatable {
    let id: String
    let kind: String
    var props: [String: Value]
    /// Set when it takes the place of something with another id.
    var instead: String?
    var place: String { instead ?? id }
    func text(_ key: String) -> String { if case .text(let s)? = props[key] { s } else { "" } }
    func flag(_ key: String) -> Bool { props[key] == .flag(true) }
}

@MainActor @Observable final class Luna {
    enum State: String { case idle, listening, working, hold, done }

    private(set) var state = State.idle
    private(set) var words = ""
    private(set) var settled = false
    private(set) var glance: Glance?
    private(set) var soft = false
    private(set) var say: String?
    private(set) var trouble: String?
    private(set) var draft: String?
    /// Which message is waiting, and since when.
    @ObservationIgnored private var number: Int?
    @ObservationIgnored private var shown = ContinuousClock.now
    private(set) var hold: Hold?
    private(set) var moments: [Moment] = []
    /// What was done is on show only while it is news. After that, old business stays out of the way.
    private(set) var recalling = false
    @ObservationIgnored private var forget: Task<Void, Never>?
    private(set) var marked: String?
    private(set) var day: Row?
    private(set) var lede: Row?
    /// A capability's own page. Only one of `day` and `page` is there at a time.
    private(set) var page: Row?
    /// The rows of the day, or the blocks of the page.
    private(set) var rows: [Row] = []
    /// What is being typed, or nil when not typing.
    var typing: String? { didSet { if let typing, !typing.isEmpty, oldValue?.isEmpty == true { stopListening() } } }
    var pointing: String?
    /// Awake means Luna has something on screen.
    private(set) var awake = false
    /// Put away while a message still waits: only an amber light is left on the line.
    private(set) var folded = false
    /// How tall the content is, so the dusk can be just tall enough to read it on.
    var height: CGFloat = 0 { didSet { if height != oldValue { onChange() } } }

    @ObservationIgnored var send: ([String: Any]) -> Void = { _ in }
    @ObservationIgnored var onChange: () -> Void = {}
    /// The person started typing, or put Luna away: stop listening.
    @ObservationIgnored var stopListening: () -> Void = {}
    @ObservationIgnored var onTone: (Tone) -> Void = { _ in }
    /// The tone owed when Luna next comes to rest. Only a change or a question earns one;
    /// looking at something makes no sound.
    @ObservationIgnored private var tone: Tone?
    @ObservationIgnored let timing = Timing()
    @ObservationIgnored private var sleeper: Task<Void, Never>?
    /// What is on screen is something to act on, so it stays until that is done.
    @ObservationIgnored private var stays = false

    /// Whether there is anything to press or point at. If not, every click goes to the Mac.
    var touchable: Bool { awake && (day != nil || page != nil || hold != nil || typing != nil) }
    /// The row a message is about. It stays lit where it was, and the rest of the day steps back.
    var about: Row? { (hold != nil || draft != nil) && glance?.to != nil ? rows.first { $0.id == marked } : nil }
    var showsDay: Bool { day != nil && (hold == nil && draft == nil || about != nil) }
    /// A move of something already on screen is shown in its own row, not said twice.
    var glanceInRow: Bool { showsDay && glance?.to != nil && rows.contains { $0.id == marked } }

    func take(_ event: Event) {
        switch event.e {
        case "state":
            state = State(rawValue: event.state ?? "") ?? .idle
            if state == .done || state == .hold {
                timing.finished()
                if let tone { onTone(tone) }
                tone = nil
            }
        case "heard":
            words = event.text ?? ""
            settled = event.done ?? false
            tone = nil
            if !words.isEmpty { timing.firstWords() }
        case "glance":
            (glance, soft) = (event.glance, event.soft ?? false)
            timing.firstContent()
        case "mark": marked = event.id
        case "say": say = event.text
            timing.firstContent()
        case "trouble": (trouble, glance) = (event.text, nil)
        case "draft": draft = event.text
        case "hold":
            if event.hold != hold { tone = .needsYes }
            if event.number != number { shown = .now }
            (hold, draft, number) = (event.hold, nil, event.number)
        case "held": (hold, draft) = (nil, nil)
        case "undrafted": draft = nil // on a page now, or never to be finished
        case "moments":
            if event.list != moments { tone = .done; recall() }
            moments = event.list ?? []
        case "patch": if let patch = event.patch { apply(patch); timing.firstContent() }
        default: return
        }
        stir()
    }

    private func recall() {
        recalling = true
        forget?.cancel()
        forget = Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.5))
            if !Task.isCancelled { self?.recalling = false }
        }
    }

    private func apply(_ p: Patch) {
        switch p.op {
        case "put":
            let row = Row(id: p.id, kind: p.kind ?? "", props: p.props ?? [:])
            switch row.kind {
            case "day": (day, page, lede, rows) = (row, nil, nil, [])
            case "page": (day, page, lede, rows) = (nil, row, nil, [])
            case "lede": lede = row
            case "event", "task", "mail", "prose", "item", "note": rows.insert(row, at: min(p.at ?? rows.count, rows.count))
            default: break // "rows" only groups the day's rows
            }
        case "set":
            let props = p.props ?? [:]
            if p.id == day?.id { day?.props.merge(props) { $1 } } else if p.id == page?.id { page?.props.merge(props) { $1 } } else if p.id == lede?.id { lede?.props.merge(props) { $1 } } else if let i = rows.firstIndex(where: { $0.id == p.id }) { rows[i].props.merge(props) { $1 } }
        case "del":
            if [day?.id, page?.id].contains(p.id) { (day, page, lede, rows) = (nil, nil, nil, []) } else { rows.removeAll { $0.id == p.id } }
        default: break
        }
    }

    /* what the person does */

    func listen() {
        (words, settled, glance, say, trouble) = ("", false, nil, nil, nil)
        typing = nil
        (folded, stays) = (false, false)
        send(["c": "listen"])
        state = .listening // shown at once; the core will agree
        stir()
    }
    func hear(_ text: String, done: Bool) {
        if done && text.isEmpty {
            send(["c": "cancel"])
            return complain("I didn’t hear anything. Hold right Command, or tap it, and talk.")
        }
        var command: [String: Any] = ["c": "hear", "text": text, "done": done]
        if let pointing { command["pointing"] = pointing }
        send(command)
    }
    func complain(_ text: String) { typing = nil; (trouble, glance) = (text, nil); state = hold == nil ? .idle : .hold; stir() }
    /// Says something the person has to act on. It stays until they do, unless they know it already.
    func instruct(_ text: String, stays: Bool = true) { clearLines(); say = text; self.stays = stays; stir() }
    /// Answers the message on show and no other. One that has only just appeared was not read yet,
    /// so the second press of a double click does not send it.
    func answer(_ yes: Bool) {
        guard let number, !yes || shown.duration(to: .now) > .milliseconds(600) else { return }
        send(["c": "answer", "yes": yes, "number": number])
    }
    func tick(_ row: Row) { send(["c": "touch", "verb": "tasks.set_done", "args": ["id": row.id, "done": !row.flag("done")]]) }
    func back() { clearLines(); send(["c": "back"]) }
    func forward() { clearLines(); send(["c": "forward"]) }
    func cancel() { send(["c": "cancel"]) }
    /// After a tap: speak or type, whichever comes first.
    func invite() { typing = ""; stir() }
    func submit() {
        let text = (typing ?? "").trimmingCharacters(in: .whitespaces)
        typing = nil
        text.isEmpty ? stir() : hear(text, done: true)
    }
    private func clearLines() { (words, glance, say, trouble) = ("", nil, nil, nil) }

    /// Everything steps back. A message waiting for a yes is kept, folded into an amber line.
    func putAway() {
        stopListening()
        typing = nil
        stays = false
        clearLines()
        send(["c": "dismiss"])
        folded = hold != nil
        awake = false
        sleeper?.cancel()
        onChange()
    }

    /// Something happened: be on screen, and leave by yourself once it has been seen.
    private func stir() {
        if hold == nil { folded = false }
        awake = !folded && (awake || state != .idle || say != nil || trouble != nil || typing != nil || glance != nil || hold != nil)
        sleeper?.cancel()
        let resting = state == .idle || state == .done
        if resting && day == nil && page == nil && typing == nil && !stays {
            let seconds = trouble != nil || say != nil ? 12.0 : 5.0
            sleeper = Task { [weak self] in
                try? await Task.sleep(for: .seconds(seconds))
                guard !Task.isCancelled, let self else { return }
                self.clearLines()
                self.awake = false
                self.onChange()
            }
        }
        onChange()
    }

    func coreIsGone() { Log.note("the core stopped by itself"); complain("Luna’s core has stopped. Quit Luna from the moon in the menu bar and open it again."); stays = true; stir() }
}

/// Times for one press of the key, kept as numbers only: what was said is never written down.
@MainActor final class Timing {
    private var down: CFTimeInterval = 0, up: CFTimeInterval = 0
    private var line: [String: Double] = [:]
    private var log: URL? = {
        guard let path = ProcessInfo.processInfo.environment["LUNA_TIMINGS"] else { return nil }
        return URL(filePath: path)
    }()
    func keyDown() { (down, up, line) = (CACurrentMediaTime(), 0, [:]) }
    func firstLight(_ at: CFTimeInterval) { note("light", at - down) }
    func firstWords() { note("words", CACurrentMediaTime() - down) }
    func firstContent() { note("content", CACurrentMediaTime() - down) }
    func keyUp() { up = CACurrentMediaTime() }
    func finished() {
        guard up > 0 else { return }
        note("release_to_finished", CACurrentMediaTime() - up)
        write(line)
        up = 0
    }
    private func note(_ key: String, _ seconds: Double) { if down > 0, line[key] == nil { line[key] = (seconds * 10000).rounded() / 10 } }
    func write(_ values: [String: Double]) {
        guard let log, var data = try? JSONSerialization.data(withJSONObject: values, options: .sortedKeys) else { return }
        data.append(10)
        if let file = try? FileHandle(forWritingTo: log) { file.seekToEndOfFile(); file.write(data); try? file.close() } else { try? data.write(to: log) }
    }
}
