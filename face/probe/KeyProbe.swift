// Can an app opened the ordinary way see the right Command key on this Mac?
//
// One press, read every way that needs no permission, at the same pace and from the same kind
// of window as Luna. It writes states and times only, for the Command keys and nothing else:
// ~/Library/Application Support/Luna/key-probe.txt

import AppKit
import Carbon.HIToolbox
import SwiftUI

/// What each way of looking says at one moment.
struct Look: Equatable {
    /// The way Luna looks today.
    var luna = false
    var hardware = false
    var flagsSession = false, flagsHardware = false
    var anyCommand = false
    var left = false
    /// Only while this window has the front: the key as macOS delivers it to an app.
    var delivered: UInt16?

    var otherWay: Bool { hardware || flagsSession || flagsHardware || delivered == 54 }
    var words: String {
        func say(_ name: String, _ on: Bool) -> String { "\(name) \(on ? "YES" : "no")" }
        return [say("luna's way", luna), say("hardware state", hardware), say("session flags", flagsSession), say("hardware flags", flagsHardware), say("any command", anyCommand), say("left", left), "delivered \(delivered.map { "\($0)" } ?? "-")"].joined(separator: " | ")
    }
}

@MainActor @Observable final class Probe {
    enum Stage: CaseIterable { case waiting, seen, seenAnotherWay, leftOne, done, doneAnotherWay }
    var stage = Stage.waiting
    var inFront = false

    @ObservationIgnored private var last = Look()
    @ObservationIgnored private var delivered: UInt16?
    @ObservationIgnored private var changes = Probe.changesSoFar
    @ObservationIgnored private var since: TimeInterval?
    @ObservationIgnored private var sawLunasWay = false
    @ObservationIgnored private var lastTick = ProcessInfo.processInfo.systemUptime
    @ObservationIgnored private var log: FileHandle?

    private static var changesSoFar: UInt32 { CGEventSource.counterForEventType(.combinedSessionState, eventType: .flagsChanged) }

    func begin() {
        let folder = URL.applicationSupportDirectory.appending(path: "Luna")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appending(path: "key-probe.txt")
        if !FileManager.default.fileExists(atPath: file.path) { FileManager.default.createFile(atPath: file.path, contents: nil) }
        log = try? FileHandle(forWritingTo: file)
        _ = try? log?.seekToEnd()
        // These only ask how things stand. None of them makes macOS show a prompt.
        note("opened | input monitoring \(CGPreflightListenEventAccess() ? "allowed" : "not allowed") | accessibility \(AXIsProcessTrusted() ? "allowed" : "not allowed") | secure typing \(IsSecureEventInputEnabled() ? "on" : "off") | in front \(NSApp.isActive ? "yes" : "no")")
        NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
            let (code, down) = (event.keyCode, event.modifierFlags.contains(.command))
            if code == 54 || code == 55 { MainActor.assumeIsolated { self?.delivered = down ? code : nil } }
            return event
        }
        let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.check() } }
        timer.tolerance = 0.004
        RunLoop.main.add(timer, forMode: .common)
    }

    private func note(_ line: String) {
        try? log?.write(contentsOf: Data("\(Date.now.formatted(.iso8601.time(includingFractionalSeconds: true)))  \(line)\n".utf8))
    }

    private func check() {
        let now = ProcessInfo.processInfo.systemUptime
        if now - lastTick > 0.25 { note("held up: \(Int((now - lastTick) * 1000)) ms between two looks") }
        lastTick = now

        // Bits 0x10 and 0x08 of the flags are the right and the left Command key.
        let session = CGEventSource.flagsState(.combinedSessionState).rawValue, hardware = CGEventSource.flagsState(.hidSystemState).rawValue
        let look = Look(
            luna: CGEventSource.keyState(.combinedSessionState, key: 54),
            hardware: CGEventSource.keyState(.hidSystemState, key: 54),
            flagsSession: session & 0x10 != 0, flagsHardware: hardware & 0x10 != 0,
            anyCommand: (session | hardware) & CGEventFlags.maskCommand.rawValue != 0,
            left: CGEventSource.keyState(.combinedSessionState, key: 55) || (session | hardware) & 0x08 != 0 || delivered == 55,
            delivered: delivered)
        let counted = Self.changesSoFar
        if look != last {
            note("\(look.words) | in front \(NSApp.isActive ? "yes" : "no")")
        } else if counted != changes {
            note("a modifier key changed, and no way of looking saw a Command key change")
        }
        (changes, last) = (counted, look)
        follow(look, now)
    }

    private func follow(_ look: Look, _ now: TimeInterval) {
        guard stage != .done, stage != .doneAnotherWay else { return }
        if look.luna || look.otherWay || (look.anyCommand && !look.left) {
            since = since ?? now
            sawLunasWay = sawLunasWay || look.luna
            stage = sawLunasWay ? .seen : .seenAnotherWay
        } else if let start = since {
            since = nil
            note("let go after \(String(format: "%.1f", now - start)) s | luna's way \(sawLunasWay ? "saw it" : "did NOT see it")")
            stage = now - start < 1 ? .waiting : sawLunasWay ? .done : .doneAnotherWay
            sawLunasWay = false
            if stage != .waiting { DispatchQueue.main.asyncAfter(deadline: .now() + 20) { NSApp.terminate(nil) } }
        } else {
            stage = look.left ? .leftOne : .waiting
        }
    }

    func comeForward() {
        inFront = true
        note("said nothing happened; asked to come to the front")
        NSApp.activate()
    }
}

struct ProbeView: View {
    let probe: Probe

    private var words: (String, String) {
        switch probe.stage {
        case .waiting: probe.inFront
            ? ("Hold the right Command key once more, for three seconds.", "If the circle still stays grey, that is an answer too. Press Close.")
            : ("Hold the right Command key for three seconds.", "It is just to the right of the space bar. The circle turns blue if this Mac lets me see it.")
        case .seen: ("I see it. Now let go.", " ")
        case .seenAnotherWay: ("I see it, but not the way Luna looks. Now let go.", " ")
        case .leftOne: ("That is the left one.", "Use the Command key to the right of the space bar.")
        case .done: ("Luna can see the key. Thank you.", "This closes by itself.")
        case .doneAnotherWay: ("I saw the key. Luna’s way of looking did not. Thank you.", "This closes by itself.")
        }
    }
    private var lit: Bool { probe.stage != .waiting && probe.stage != .leftOne }

    var body: some View {
        VStack(spacing: 18) {
            Circle().fill(lit ? Color.blue : Color.gray.opacity(0.35)).frame(width: 64, height: 64)
            Text(words.0).font(.title2.weight(.medium)).fixedSize(horizontal: false, vertical: true)
            Text(words.1).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                if probe.stage == .waiting && !probe.inFront { Button("I held it and nothing happened") { probe.comeForward() } }
                Button("Close") { NSApp.terminate(nil) }
            }
        }
        .multilineTextAlignment(.center)
        .padding(32)
        .frame(width: 480, height: 300)
    }
}

@MainActor final class ProbeApp: NSObject, NSApplicationDelegate {
    private let probe = Probe()
    private var panel: NSPanel!

    func applicationDidFinishLaunching(_ note: Notification) {
        // Draws each stage to a picture and stops, to check the window without a hand on the keyboard.
        if let folder = ProcessInfo.processInfo.environment["PROBE_PICTURES"] {
            for stage in Probe.Stage.allCases {
                probe.stage = stage
                let picture = ImageRenderer(content: ProbeView(probe: probe).background(.white)).nsImage?.tiffRepresentation
                try? picture?.write(to: URL(filePath: folder).appending(path: "\(stage).tiff"))
            }
            return NSApp.terminate(nil)
        }
        panel = NSPanel(contentRect: .init(x: 0, y: 0, width: 480, height: 300), styleMask: [.titled, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.title = "Luna key check"
        panel.level = .statusBar
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.contentView = NSHostingView(rootView: ProbeView(probe: probe))
        panel.center()
        panel.orderFrontRegardless()
        probe.begin()
        DispatchQueue.main.asyncAfter(deadline: .now() + 1800) { NSApp.terminate(nil) }
    }
}

@main enum Main {
    @MainActor static func main() {
        let app = NSApplication.shared
        let delegate = ProbeApp()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }
}
