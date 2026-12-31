// The one key: hold right Command to talk, tap it to type or to put Luna away.
//
// It reads the state of that single key a few dozen times a second, which needs no
// permission and never sees what is typed. If any other key joins it, it was a shortcut
// (right Command + C, say) and Luna steps back.

import AppKit

@MainActor final class Key {
    var onDown: () -> Void = {}
    var onUp: () -> Void = {}
    var onTap: () -> Void = {}
    var onShortcut: () -> Void = {}
    /// Called on every check, for things that follow the pointer.
    var onTick: () -> Void = {}

    private var timer: Timer?
    private var downAt: TimeInterval?
    private var keysAtDown: UInt32 = 0
    private static let rightCommand: CGKeyCode = 54
    private static let tap: TimeInterval = 0.22

    func start() {
        let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.check() } }
        timer.tolerance = 0.004
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    private func check() {
        onTick()
        let down = CGEventSource.keyState(.combinedSessionState, key: Self.rightCommand)
        let keys = CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
        switch (downAt, down) {
        case (nil, true):
            (downAt, keysAtDown) = (ProcessInfo.processInfo.systemUptime, keys)
            onDown()
        case (let at?, true) where at > 0 && keys != keysAtDown:
            downAt = 0 // a shortcut: ignore the rest of this press
            onShortcut()
        case (let at?, false):
            downAt = nil
            if at > 0 { ProcessInfo.processInfo.systemUptime - at < Self.tap ? onTap() : onUp() }
        default: break
        }
    }
}
