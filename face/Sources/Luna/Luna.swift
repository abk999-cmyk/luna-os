// What the face knows. It only follows events from the core; it decides nothing about the
// world, only how much of the screen an answer needs and when to step back.

import AppKit
import Observation

struct Row: Identifiable, Equatable {
    let id: String
    let kind: String
    var props: [String: Value]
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
    private(set) var hold: Hold?
    private(set) var moments: [Moment] = []
    private(set) var marked: String?
    private(set) var day: Row?
    private(set) var lede: Row?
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
    @ObservationIgnored let timing = Timing()
    @ObservationIgnored private var sleeper: Task<Void, Never>?
    /// What is on screen is something to act on, so it stays until that is done.
    @ObservationIgnored private var stays = false

    /// Whether there is anything to press or point at. If not, every click goes to the Mac.
    var touchable: Bool { awake && (day != nil || hold != nil || typing != nil) }
    var showsDay: Bool { day != nil && hold == nil && draft == nil }
    /// A move of something already on screen is shown in its own row, not said twice.
    var glanceInRow: Bool { showsDay && glance?.to != nil && rows.contains { $0.id == marked } }

    func take(_ event: Event) {
        switch event.e {
        case "state":
            state = State(rawValue: event.state ?? "") ?? .idle
            if state == .done || state == .hold { timing.finished() }
        case "heard":
            words = event.text ?? ""
            settled = event.done ?? false
            if !words.isEmpty { timing.firstWords() }
        case "glance":
            (glance, soft) = (event.glance, event.soft ?? false)
            timing.firstContent()
        case "mark": marked = event.id
        case "say": say = event.text
            timing.firstContent()
        case "trouble": trouble = event.text
        case "draft": draft = event.text
        case "hold": (hold, draft) = (event.hold, nil)
        case "held": (hold, draft) = (nil, nil)
        case "moments": moments = event.list ?? []
        case "patch": if let patch = event.patch { apply(patch); timing.firstContent() }
        default: return
        }
        stir()
    }

    private func apply(_ p: Patch) {
        switch p.op {
        case "put":
            let row = Row(id: p.id, kind: p.kind ?? "", props: p.props ?? [:])
            switch row.kind {
            case "day": day = row
            case "lede": lede = row
            case "rows": rows = []
            default: rows.insert(row, at: min(p.at ?? rows.count, rows.count))
            }
        case "set":
            let props = p.props ?? [:]
            if p.id == day?.id { day?.props.merge(props) { $1 } } else if p.id == lede?.id { lede?.props.merge(props) { $1 } } else if let i = rows.firstIndex(where: { $0.id == p.id }) { rows[i].props.merge(props) { $1 } }
        case "del":
            if p.id == day?.id { (day, lede, rows) = (nil, nil, []) } else { rows.removeAll { $0.id == p.id } }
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
    func complain(_ text: String) { typing = nil; trouble = text; state = hold == nil ? .idle : .hold; stir() }
    /// Says something the person has to act on. It stays until they do, unless they know it already.
    func instruct(_ text: String, stays: Bool = true) { clearLines(); say = text; self.stays = stays; stir() }
    func answer(_ yes: Bool) { send(["c": "answer", "yes": yes]) }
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
        if resting && day == nil && typing == nil && !stays {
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
