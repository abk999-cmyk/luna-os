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
    override var canBecomeKey: Bool { true }

    /// Two fingers back undoes; forward brings it back. One step for each gesture.
    override func scrollWheel(with event: NSEvent) {
        if event.phase == .began { pulled = 0 }
        guard event.momentumPhase.isEmpty, pulled.isFinite else { return }
        pulled += abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY) ? event.scrollingDeltaX : event.scrollingDeltaY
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

@MainActor final class App: NSObject, NSApplicationDelegate {
    private let luna = Luna()
    private let key = Key()
    private let ear = Ear()
    private var core: Core!
    private var light: Light!
    private var layer: Layer!
    private var menu: NSStatusItem!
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
        let live = environment["LUNA_REHEARSE"] == nil || environment["LUNA_VOICES"] != nil
        core = Core(live: live, onEvent: { [luna] in luna.take($0) }, onGone: { [luna] in luna.coreIsGone() })
        luna.send = { [weak self] in self?.core.send($0) }
        luna.onChange = { [weak self] in self?.follow() }
        ear.onWords = { [weak self] words, done in self?.heard(words, done) }
        ear.onTrouble = { [luna] in luna.complain($0) }
        key.onDown = { [weak self] in self?.pressed() }
        key.onUp = { [weak self] in self?.released() }
        key.onTap = { [weak self] in self?.tapped() }
        key.onShortcut = { [weak self] in self?.steppedOn() }
        key.onTick = { [weak self] in self?.followPointer() }
        buildMenu()

        if let folder = environment["LUNA_REHEARSE"] {
            return Rehearsal(luna: luna, layer: layer, light: light, ear: ear, folder: folder, voices: environment["LUNA_VOICES"]).begin()
        }
        key.start()
        Task {
            await ear.prepare()
            if await ear.ask() { luna.greet() } else { luna.complain("Without the microphone I can still read: tap right Command and type.") }
        }
    }

    func applicationWillTerminate(_ note: Notification) { core?.stop() }

    /* ---- the key ---- */

    private func pressed() {
        wasFolded = luna.folded
        luna.timing.keyDown()
        light.onNextFrame = { [luna] in luna.timing.firstLight($0) }
        layer.orderFrontRegardless()
        light.mood = .listening
        luna.listen()
        ear.names = luna.rows.map { $0.text("title") }
        ear.start()
    }
    private func released() {
        luna.timing.keyUp()
        Task { await ear.finish() }
    }
    private func tapped() {
        ear.cancel()
        luna.cancel()
        if wasFolded { luna.unfold() } else if wasAwake { luna.putAway() } else { luna.type(); layer.makeKeyAndOrderFront(nil) }
    }
    private func steppedOn() {
        ear.cancel()
        luna.cancel()
        if !wasAwake || wasFolded { luna.putAway() }
    }
    /// Whether something was on screen before this press began.
    private var wasAwake = false
    private var wasFolded = false

    private func heard(_ words: String, _ done: Bool) { luna.hear(words, done: done) }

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
            wasAwake = false
            if layer.isKeyWindow { layer.resignKey() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
                guard let self, !luna.awake else { return }
                if !luna.folded { layer.orderOut(nil) }
                let gaps = light.takeFrames().filter { $0 < 100 }.sorted()
                if gaps.count > 60 { luna.timing.write(["frames": Double(gaps.count), "frame_ms_median": gaps[gaps.count / 2], "frame_ms_p99": gaps[gaps.count * 99 / 100], "late_frames": Double(gaps.filter { $0 > 12.5 }.count)]) }
            }
        }
        if luna.awake, luna.state != .listening { wasAwake = true }
    }

    /// The Mac stays usable: clicks and scrolls reach Luna only where Luna has something to touch.
    private func followPointer() {
        guard luna.awake else { return layer.ignoresMouseEvents = true }
        let at = NSEvent.mouseLocation
        layer.ignoresMouseEvents = !(layer.frame.contains(at) && at.y - layer.frame.minY < luna.height + 20)
    }

    /* ---- the menu ---- */

    private func buildMenu() {
        menu = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        menu.button?.image = NSImage(systemSymbolName: "moon", accessibilityDescription: "Luna")
        let items = NSMenu()
        for (title, action) in [("Type to Luna", #selector(type)), ("Use a copy of my calendar", #selector(useMine)), ("Use the made-up week", #selector(useMadeUp)), ("Quit Luna", #selector(quit))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            items.addItem(item)
        }
        menu.menu = items
    }
    @objc private func type() { luna.type(); layer.makeKeyAndOrderFront(nil) }
    @objc private func quit() { NSApp.terminate(nil) }
    @objc private func useMine() {
        Task {
            guard let events = await RealCalendar.copy() else { return luna.complain("I can’t read your calendar. You can allow it in System Settings, Privacy, Calendars.") }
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
