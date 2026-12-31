// A rehearsal for the eye: plays the demo with the recorded model over a stand-in document
// and saves pictures of Luna's own windows. Used to review the design; no microphone, no
// live model, nothing real on screen.  LUNA_REHEARSE=<folder> Luna.app/Contents/MacOS/Luna
//
// With LUNA_VOICES=<folder of recordings> it measures instead: each recording is spoken to
// Luna through the real recogniser and the live model, and only times are written down.

import AVFoundation
import AppKit
import SwiftUI

@MainActor final class Rehearsal {
    private let luna: Luna, layer: Layer, light: Light, ear: Ear, folder: URL, voices: URL?
    private var paper: NSWindow!

    init(luna: Luna, layer: Layer, light: Light, ear: Ear, folder: String, voices: String?) {
        (self.luna, self.layer, self.light, self.ear) = (luna, layer, light, ear)
        (self.folder, self.voices) = (URL(filePath: folder), voices.map { URL(filePath: $0) })
    }

    func begin() {
        paper = NSWindow(contentRect: layer.frame, styleMask: .borderless, backing: .buffered, defer: false)
        paper.contentView = NSHostingView(rootView: Paper())
        paper.level = .statusBar
        paper.ignoresMouseEvents = true
        paper.orderFrontRegardless()
        Task { if let voices { await measure(voices) } else { await play() } }
    }

    private func measure(_ voices: URL) async {
        await ear.prepare()
        let files = ((try? FileManager.default.contentsOfDirectory(at: voices, includingPropertiesForKeys: nil)) ?? []).filter { $0.pathExtension == "aiff" }
        for file in files.sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
            luna.timing.keyDown()
            light.onNextFrame = { [luna] in luna.timing.firstLight($0) }
            layer.orderFrontRegardless()
            luna.listen()
            ear.recording = file
            ear.start()
            let length = (try? AVAudioFile(forReading: file)).map { Double($0.length) / $0.processingFormat.sampleRate } ?? 0
            try? await Task.sleep(for: .seconds(length + 0.15))
            luna.timing.keyUp()
            await ear.finish()
            let deadline = ContinuousClock.now + .seconds(8)
            while luna.state == .listening || luna.state == .working, ContinuousClock.now < deadline { try? await Task.sleep(for: .milliseconds(20)) }
            try? await Task.sleep(for: .milliseconds(700))
        }
        shoot("live")
        luna.back()
        luna.answer(false)
        luna.putAway()
        try? await Task.sleep(for: .milliseconds(900))
        NSApp.terminate(nil)
    }

    private func play() async {
        func wait(_ ms: Int) async { try? await Task.sleep(for: .milliseconds(ms)) }
        func say(_ text: String, _ shots: [(Int, String)]) async {
            luna.timing.keyDown()
            light.onNextFrame = { [luna] in luna.timing.firstLight($0) }
            layer.orderFrontRegardless()
            luna.listen()
            let words = text.split(separator: " ")
            for i in words.indices {
                await wait(110)
                luna.hear(words[...i].joined(separator: " "), done: false)
                if let shot = shots.first(where: { $0.0 == i }) { await wait(260); shoot(shot.1) }
            }
            luna.timing.keyUp()
            luna.hear(text, done: true)
        }
        await wait(500)
        await say("What’s on my plate today?", [(3, "1-forming")])
        await wait(900); shoot("2-day")
        luna.pointing = "ev-dentist"
        await say("Move this to Thursday, no, Friday and tell them", [(6, "3-correcting")])
        luna.pointing = nil
        await wait(250); shoot("4-moved")
        await wait(1500); shoot("5-hold")
        luna.putAway()
        await wait(900); shoot("6-folded")
        await say("Send it", [])
        await wait(350); shoot("7-bloom")
        await wait(350); shoot("7-sent")
        luna.back()
        await wait(700); shoot("8-correction")
        luna.answer(false)
        await wait(600)
        luna.complain("I could not get an answer. Your day, ticking, moving and undo still work.")
        await wait(700); shoot("9-trouble")
        luna.putAway()
        await wait(500)
        await playPages(wait)
        NSApp.terminate(nil)
    }

    /// The recording has no pages in it, so these are told to the face as the core would.
    private func playPages(_ wait: (Int) async -> Void) async {
        let piece = "Sam, you have been the steady one for eleven years. When a launch went wrong you were the person who put the kettle on first and asked questions second.\n\nWe will miss the notes in the margins, the good pens, and the way you said “show me” when somebody told you a thing could not be done.\n\nGo and build the boat. We expect to be invited."
        tell(["e": "heard", "text": "Write a short goodbye for Sam", "done": true], ["e": "state", "state": "working"])
        for end in stride(from: 20, to: piece.count, by: 14) {
            tell(["e": "draft", "text": String(piece.prefix(end))])
            await wait(30)
            if end == 244 { await wait(300); shoot("10-writing") }
        }
        put("page", "page", ["title": "Goodbye, Sam", "meta": "Written just now"])
        put("piece", "prose", ["text": piece, "copy": true], at: 0)
        tell(["e": "undrafted"])
        tell(["e": "state", "state": "done"])
        await wait(800); shoot("11-written")

        tell(["e": "heard", "text": "Find the lease", "done": true], ["e": "patch", "patch": ["op": "del", "id": "page"]])
        put("page", "page", ["title": "Three files mention the lease", "meta": "In Documents"])
        for (i, file) in [("PDF", "Lease 2026, signed", "Yesterday"), ("DOC", "Questions for the landlord", "Mon 4 Jan"), ("PDF", "Lease 2025", "Last year")].enumerated() {
            put("file\(i)", "item", ["lead": file.0, "title": file.1, "meta": file.2, "tap": #"{"verb":"files.open","args":{}}"#], at: i)
        }
        put("where", "note", ["text": "Looked by what is in them, not only by name."], at: 3)
        await wait(700); shoot("12-found")

        tell(["e": "patch", "patch": ["op": "del", "id": "page"]])
        put("page", "page", ["title": "Everything about Sam", "meta": "Longer than its place"])
        put("piece", "prose", ["text": Array(repeating: piece, count: 3).joined(separator: "\n\n"), "copy": true], at: 0)
        await wait(700); shoot("13-long")
    }
    private func put(_ id: String, _ kind: String, _ props: [String: Any], at: Int? = nil) {
        tell(["e": "patch", "patch": ["op": "put", "id": id, "kind": kind, "props": props, "at": at ?? 0]])
    }
    private func tell(_ events: [String: Any]...) {
        for event in events {
            if let line = try? JSONSerialization.data(withJSONObject: event), let event = try? JSONDecoder().decode(Event.self, from: line) { luna.take(event) }
        }
    }

    /// A picture of Luna's own two windows. Other apps are never captured.
    private func shoot(_ name: String) {
        typealias Capture = @convention(c) (CGRect, CFArray, UInt32) -> Unmanaged<CGImage>?
        guard let symbol = dlsym(dlopen(nil, RTLD_NOW), "CGWindowListCreateImageFromArray") else { return print("no capture") }
        var ids: [UnsafeRawPointer?] = [layer.windowNumber, paper.windowNumber].map { UnsafeRawPointer(bitPattern: $0) }
        guard let list = CFArrayCreate(nil, &ids, ids.count, nil), let image = unsafeBitCast(symbol, to: Capture.self)(.null, list, 0)?.takeRetainedValue() else { return print("no picture") }
        try? NSBitmapImageRep(cgImage: image).representation(using: .jpeg, properties: [.compressionFactor: 0.85])?.write(to: folder.appending(path: name + ".jpg"))
    }
}

private struct Paper: View {
    var body: some View {
        ZStack {
            LinearGradient(colors: [Color(red: 0.97, green: 0.89, blue: 0.82), Color(red: 0.78, green: 0.84, blue: 0.95)], startPoint: .topLeading, endPoint: .bottomTrailing)
            VStack(alignment: .leading, spacing: 14) {
                Text("Q1 plan, draft").font(.system(size: 26, weight: .semibold))
                ForEach(0..<16) { i in Text(["The first quarter is about fewer things done well.", "We ship the small version first and listen before adding to it.", "Each team names the one number it is responsible for."][i % 3]).font(.system(size: 15)) }
                Spacer()
            }
            .foregroundStyle(.black.opacity(0.8)).padding(50).frame(width: 720, alignment: .leading).background(.white).clipShape(RoundedRectangle(cornerRadius: 12)).padding(.vertical, 60)
        }
    }
}
