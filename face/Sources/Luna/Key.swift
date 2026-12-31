// The one key. Hold right Command and talk, or tap it and talk: both work.
//
// It looks at that single key a few dozen times a second, which needs no permission and never
// sees what is typed. If any other key joins it, it was a shortcut (right Command + C, say)
// and Luna steps back.
//
// macOS keeps two records of what is held. The one by key code never shows the right Command
// key; the one by modifier flag does. `probe/` is how that was found, with a real press.

import AppKit

@MainActor final class Key {
    var onDown: () -> Void = {}
    /// Let go after holding.
    var onUp: () -> Void = {}
    /// Let go at once.
    var onTap: () -> Void = {}
    var onShortcut: () -> Void = {}
    /// The left Command key was held by itself. Only watched while someone is still learning.
    var onWrongKey: (() -> Void)?
    /// Called on every check, for things that follow the pointer.
    var onTick: () -> Void = {}

    /// The flag macOS raises for each Command key (NX_DEVICERCMDKEYMASK and NX_DEVICELCMDKEYMASK).
    enum Command: UInt64 { case right = 0x10, left = 0x08 }
    /// Whether a key is down. Replaced when checking Luna without a hand on the keyboard.
    var isDown: (Command) -> Bool = { CGEventSource.flagsState(.hidSystemState).rawValue & $0.rawValue != 0 }

    private var timer: Timer?
    private var right = Press(), left = Press()
    static let tap: TimeInterval = 0.25

    /// One press of one key, from down to up.
    struct Press {
        enum Change { case down, up(held: TimeInterval), joined }
        private var since: TimeInterval?
        private var others: UInt32 = 0
        private var spoiled = false

        mutating func see(down: Bool, others now: UInt32, at time: TimeInterval) -> Change? {
            guard let start = since else {
                if down { (since, others, spoiled) = (time, now, false) }
                return down ? .down : nil
            }
            if !down {
                since = nil
                return spoiled ? nil : .up(held: time - start)
            }
            if now != others && !spoiled {
                spoiled = true
                return .joined
            }
            return nil
        }
    }

    func start() {
        let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.check() } }
        timer.tolerance = 0.004
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    private func check() {
        onTick()
        let now = ProcessInfo.processInfo.systemUptime
        let others = CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
        switch right.see(down: isDown(.right), others: others, at: now) {
        case .down: onDown()
        case .up(let held): held < Self.tap ? onTap() : onUp()
        case .joined: onShortcut()
        case nil: break
        }
        if let onWrongKey, case .up(let held)? = left.see(down: isDown(.left), others: others, at: now) { if held < 30 { onWrongKey() } }
    }
}
