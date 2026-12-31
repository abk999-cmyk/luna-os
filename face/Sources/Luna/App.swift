// Luna's place on the Mac: a clear layer above everything, asleep until the key goes down.

import AppKit
import SwiftUI

@main enum Main {
    @MainActor static func main() {
        let app = NSApplication.shared
        let delegate = App()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }
}

/// Takes typing without taking the front from the app you are in.
final class Layer: NSPanel {
    var onPull: (Bool) -> Void = { _ in }
    var onUndo: (Bool) -> Void = { _ in }
    private var pulled: CGFloat = 0
    /// Whether this gesture is for reading, once it has moved enough to tell.
    private var reads: Bool?
    override var canBecomeKey: Bool { true }

    /// Two fingers back undoes; forward brings it back. One step for each gesture. Only a
    /// sideways pull does this: up and down is for reading, and must never undo anything.
    /// A gesture is one or the other from its first movement to its last.
    override func sendEvent(_ event: NSEvent) {
        guard event.type == .scrollWheel else { return super.sendEvent(event) }
        let (x, y) = (event.scrollingDeltaX, event.scrollingDeltaY)
        if event.phase == .began { (pulled, reads) = (0, nil) }
        if event.phase.isEmpty && event.momentumPhase.isEmpty { reads = true } // a mouse wheel
        if reads == nil, x != 0 || y != 0 { reads = abs(y) >= abs(x) }
        if reads ?? true { return super.sendEvent(event) }
        guard event.momentumPhase.isEmpty, pulled.isFinite else { return }
        pulled += x
        if abs(pulled) > 60 {
            onPull(pulled > 0)
            pulled = .infinity // spent until the next gesture
        }
    }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.modifierFlags.contains(.command), event.charactersIgnoringModifiers?.lowercased() == "z" { onUndo(!event.modifierFlags.contains(.shift)); return true }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor final class App: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private let luna = Luna()
    private let key = Key()
    private let ear = Ear()
    private var core: Core!
    private var light: Light!
    private var layer: Layer!
    private var menu: NSStatusItem!
    private let microphone = NSMenuItem(title: "", action: nil, keyEquivalent: "")
    private var measuring: Timer?

    func applicationDidFinishLaunching(_ note: Notification) {
        guard let screen = NSScreen.main, let light = Light(screen.frame) else { return NSApp.terminate(nil) }
        self.light = light
        light.voice = { [ear] in MainActor.assumeIsolated { ear.level } }

        layer = Layer(contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        layer.level = .statusBar
        layer.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        layer.isOpaque = false
        layer.backgroundColor = .clear
        layer.hasShadow = false
        layer.hidesOnDeactivate = false
        layer.ignoresMouseEvents = true
        let root = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
        let face = NSHostingView(rootView: Face(luna: luna))
        for view in [light.view, face] as [NSView] {
            view.frame = root.bounds
            view.autoresizingMask = [.width, .height]
            root.addSubview(view)
        }
        layer.contentView = root
        layer.onPull = { [luna] back in back ? luna.back() : luna.forward() }
        layer.onUndo = { [luna] back in back ? luna.back() : luna.forward() }

        let environment = ProcessInfo.processInfo.environment
        let live = (environment["LUNA_REHEARSE"] == nil && environment["LUNA_CHECK"] == nil) || environment["LUNA_VOICES"] != nil
        core = Core(live: live, onEvent: { [luna] in luna.take($0) }, onGone: { [luna] in luna.coreIsGone() })
        luna.send = { [weak self] in self?.core.send($0) }
        luna.onChange = { [weak self] in self?.follow() }
        ear.onWords = { [weak self] words, done in self?.heard(words, done) }
        ear.onTrouble = { [luna] in luna.complain($0) }
        luna.stopListening = { [ear] in ear.cancel() }
        key.onDown = { [weak self] in
            Log.note("key down", NSApp.isActive ? "Luna in front" : "another app in front")
            self?.pressed()
        }
        key.onUp = { [weak self] in self?.released() }
        key.onTap = { [weak self] in self?.tapped() }
        key.onShortcut = { [weak self] in self?.steppedOn() }
        key.onTick = { [weak self] in self?.followPointer() }
        buildMenu()

        if let folder = environment["LUNA_REHEARSE"] {
            return Rehearsal(luna: luna, layer: layer, light: light, ear: ear, folder: folder, voices: environment["LUNA_VOICES"]).begin()
        }
        Log.note("opened")
        if let folder = environment["LUNA_CHECK"] {
            FirstMinute(luna: luna, key: key, ear: ear, folder: folder).begin()
        } else {
            let chime = Chime()
            luna.onTone = { chime.play($0) }
        }
        key.start()
        Task { await ear.prepare() }
        Task { await firstMinute() }
    }

    /// Nothing is assumed: each step says what is needed and stays until it is done.
    private func firstMinute() async {
        if ear.permission == .notDetermined, ear.recording == nil {
            Log.note("microphone", ear.permissionInWords)
            luna.instruct("macOS is asking whether Luna may use the microphone. Choose Allow, and we can talk.")
            await ear.ask()
        }
        Log.note("microphone", ear.permissionInWords)
        guard ear.permission == .authorized || ear.recording != nil else { return needMicrophone() }
        if learned { return luna.instruct("Hold right Command and talk.", stays: false) }
        luna.instruct("The microphone is on. Hold right Command, ask “What’s on my plate today?”, and let go.")
        remindOfOtherWay()
        key.onWrongKey = { [weak self] in
            guard let self, !learned else { return }
            Log.note("left command held")
            luna.instruct("That was the left one. Use the Command key to the right of the space bar.")
        }
    }

    /// If the key has not been seen for a while, says how to talk without it.
    private func remindOfOtherWay() {
        Task {
            try? await Task.sleep(for: .seconds(20))
            guard !used else { return }
            Log.note("no key yet")
            luna.instruct("I haven’t seen the key yet. You can also open Luna again, from Finder or Spotlight, and just talk or type.")
        }
    }

    private func needMicrophone() {
        luna.instruct("The microphone is off for Luna, so I can’t hear you. I’ve opened the setting: switch Luna on there.")
        if let settings = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone") { NSWorkspace.shared.open(settings) }
        Task {
            while ear.permission != .authorized { try? await Task.sleep(for: .seconds(1)) }
            Log.note("microphone", "allowed in settings")
            await firstMinute()
        }
    }

    /// Whether Luna has understood this person at least once. Until then it explains itself.
    private var learned: Bool {
        get { UserDefaults.standard.bool(forKey: "learned") }
        set {
            UserDefaults.standard.set(newValue, forKey: "learned")
            if newValue { key.onWrongKey = nil }
        }
    }

    /// Opening Luna while it is already open is the way in without the key.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        Log.note("opened again")
        if !ear.isListening { talk() }
        return false
    }

    /// Leaves a line, so that Luna having quit can be told apart from Luna having died.
    func applicationWillTerminate(_ note: Notification) {
        core?.stop()
        Log.note("quit")
        Log.finish()
    }

    /* ---- the key ---- */

    /// Whether anyone has got through to Luna since it opened, by the key or without it.
    private var used = false

    private func pressed() {
        used = true
        guard !ear.endsByItself || !ear.isListening else { return } // a second press ends what a tap began
        // The light answers the key first, whatever happens next.
        layer.orderFrontRegardless()
        light.mood = .listening
        guard ear.permission == .authorized || ear.recording != nil else {
            Log.note("cannot listen", "microphone \(ear.permissionInWords)")
            return ear.permission == .notDetermined ? luna.instruct("macOS is asking whether Luna may use the microphone. Choose Allow, and we can talk.") : needMicrophone()
        }
        luna.timing.keyDown()
        light.onNextFrame = { [luna] in luna.timing.firstLight($0) }
        luna.listen()
        ear.names = luna.rows.map { $0.text("title") }
        ear.start()
    }
    private func released() {
        Log.note("let go after holding")
        luna.timing.keyUp()
        Task { await ear.finish() }
    }
    /// A tap listens as well: the sentence ends at a pause, or at a second tap. A second tap
    /// with nothing said puts Luna away.
    private func tapped() {
        guard ear.isListening else { return Log.note("tap") }
        if !ear.endsByItself {
            Log.note("tap", "listening until a pause")
            ear.endsByItself = true
            luna.invite()
            layer.makeKeyAndOrderFront(nil)
        } else if luna.words.isEmpty {
            Log.note("second tap", "put away")
            luna.cancel()
            luna.putAway()
        } else {
            Log.note("second tap", "sentence finished")
            luna.timing.keyUp()
            Task { await ear.finish() }
        }
    }
    private func steppedOn() {
        Log.note("shortcut", "stepped back")
        ear.cancel()
        luna.cancel()
        if !luna.touchable { luna.putAway() }
    }

    private func heard(_ words: String, _ done: Bool) {
        if !words.isEmpty { luna.typing = nil }
        if done && !words.isEmpty && ear.recording == nil { learned = true }
        luna.hear(words, done: done)
    }

    /* ---- following along ---- */

    /// Matches the light, the dusk and the layer to what Luna is doing.
    private func follow() {
        let mood: Light.Mood = switch luna.state {
        case .listening: .listening
        case .working: .working
        case .hold: .needsYou
        case .done: .done
        case .idle: .resting
        }
        light.mood = luna.awake ? mood : luna.folded ? .waiting : .away
        // The dusk rises only as far as the content needs: a glance takes the foot of the
        // screen, a day about half. It is solid behind the words and fades out above them.
        light.reach = luna.awake ? Float(min(0.95, max(0.26, (luna.height + 40) / layer.frame.height / 0.52))) : 0
        if luna.awake {
            layer.orderFrontRegardless()
        } else {
            if layer.isKeyWindow { layer.resignKey() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
                guard let self, !luna.awake else { return }
                if !luna.folded { layer.orderOut(nil) }
                let gaps = light.takeFrames().filter { $0 < 100 }.sorted()
                if gaps.count > 60 { luna.timing.write(["frames": Double(gaps.count), "frame_ms_median": gaps[gaps.count / 2], "frame_ms_p99": gaps[gaps.count * 99 / 100], "late_frames": Double(gaps.filter { $0 > 12.5 }.count)]) }
            }
        }
    }

    /// The Mac stays usable: clicks and scrolls reach Luna only where Luna has something to touch.
    private func followPointer() {
        if ear.endIfQuiet() { luna.timing.keyUp() }
        guard luna.touchable else { return layer.ignoresMouseEvents = true }
        let at = NSEvent.mouseLocation
        layer.ignoresMouseEvents = !(layer.frame.contains(at) && at.y - layer.frame.minY < luna.height + 20)
    }

    /* ---- the menu ---- */

    private func buildMenu() {
        menu = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        menu.button?.image = NSImage(systemSymbolName: "moon", accessibilityDescription: "Luna")
        let items = NSMenu()
        items.delegate = self
        items.addItem(microphone)
        for (title, action) in [("Talk or type to Luna", #selector(talk)), ("Use a copy of my calendar", #selector(useMine)), ("Use the made-up week", #selector(useMadeUp)), ("Quit Luna", #selector(quit))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            items.addItem(item)
        }
        menu.menu = items
    }
    /// The menu always says how things stand with the microphone.
    func menuNeedsUpdate(_ menu: NSMenu) { microphone.title = "Microphone: \(ear.permissionInWords)" }
    @objc private func talk() { pressed(); tapped() }
    @objc private func quit() { NSApp.terminate(nil) }
    @objc private func useMine() {
        Task {
            guard let events = await RealCalendar.copy() else { return luna.complain("I can’t read your calendar. To allow it, open System Settings, Privacy & Security, Calendars, and switch Luna on.") }
            core.send(["c": "calendar", "today": RealCalendar.today, "events": events])
            luna.complain("I have a copy of your next two weeks. Your calendar itself will not change.")
        }
    }
    @objc private func useMadeUp() {
        core.stop()
        core = Core(live: true, onEvent: { [luna] in luna.take($0) }, onGone: { [luna] in luna.coreIsGone() })
        luna.putAway()
    }
}
