// Checks the first minute the way a newcomer lives it: a tap instead of a hold, the wrong
// key, talking before Luna is ready, saying nothing. The key and the microphone are played
// by this file; everything between them is the real app. Results go to a file, one line each.
//
//   LUNA_CHECK=<folder with today.aiff and quiet.aiff>

import AppKit

@MainActor final class FirstMinute {
    private let luna: Luna, key: Key, ear: Ear, folder: URL
    private var down: Set<Key.Command> = []
    private var report = ""

    init(luna: Luna, key: Key, ear: Ear, folder: String) {
        (self.luna, self.key, self.ear, self.folder) = (luna, key, ear, URL(filePath: folder))
    }

    func begin() {
        UserDefaults.standard.removeObject(forKey: "learned")
        key.isDown = { [weak self] side in self?.down.contains(side) ?? false }
        ear.recording = folder.appending(path: "today.aiff")
        Task { await run() }
    }

    private func wait(_ seconds: Double) async { try? await Task.sleep(for: .seconds(seconds)) }
    private func press(_ side: Key.Command, for seconds: Double) async {
        down.insert(side)
        await wait(seconds)
        down.remove(side)
    }
    private func until(_ seconds: Double, _ done: () -> Bool) async -> Bool {
        let end = ContinuousClock.now + .seconds(seconds)
        while ContinuousClock.now < end { if done() { return true }; await wait(0.05) }
        return done()
    }
    private func expect(_ promise: String, _ held: Bool) { report += "\(held ? "ok  " : "FAIL") \(promise)\n" }

    private func run() async {
        // 0. The other Command key, before Luna has ever understood this person.
        await press(.left, for: 0.4)
        expect("holding the left Command key says which one to use", await until(0.5) { self.luna.say?.contains("left one") == true })

        // The key goes down with nothing said yet: something must change at once.
        down.insert(.right)
        expect("the key going down shows at once that Luna is listening", await until(0.1) { self.luna.awake && self.luna.state == .listening })
        await wait(0.4)
        down.remove(.right)
        _ = await until(3) { !self.ear.isListening }
        luna.putAway()
        await wait(1)

        // 1. In the first moments, before the recogniser has finished loading: a click, then talking.
        await press(.right, for: 0.1)
        expect("a click keeps Luna on screen", await until(0.5) { self.luna.awake && self.luna.typing != nil })
        expect("talking after a click is heard, and ends at a pause, even right after opening", await until(8) { self.luna.showsDay && self.luna.settled })

        // 2. A click while something is already showing listens again; it does not put it away.
        await press(.right, for: 0.1)
        await wait(0.3)
        expect("a click while an answer is showing listens, and keeps the answer", luna.awake && luna.showsDay && ear.isListening)
        _ = await until(8) { !self.ear.isListening }
        luna.putAway()
        await wait(1)

        // 3. Holding.
        await press(.right, for: 1.6)
        expect("holding and talking is heard", await until(3) { self.luna.showsDay && self.luna.settled })
        luna.putAway()
        await wait(1)

        // 4. Saying nothing, holding: Luna says so, and it stays long enough to read.
        ear.recording = folder.appending(path: "quiet.aiff")
        await press(.right, for: 1)
        expect("silence is explained, and no word is invented", await until(3) { self.luna.trouble != nil })
        if luna.trouble == nil { report += "note  in silence it heard: \(luna.words)\n" } // the check's own audio, nobody's voice
        await wait(6)
        expect("the explanation is still there six seconds later", luna.awake && luna.trouble != nil)

        luna.putAway()
        await wait(1)
        await press(.right, for: 0.1)
        expect("a click and then silence is explained too, and Luna stays open", await until(9) { self.luna.trouble != nil })

        // 5. Two clicks with nothing said put Luna away.
        await press(.right, for: 0.1)
        await wait(0.5)
        await press(.right, for: 0.1)
        expect("a second click with nothing said puts Luna away", await until(1) { !self.luna.awake && !self.ear.isListening })

        // 6. No key at all: opening Luna a second time, as from Finder or Spotlight.
        ear.recording = folder.appending(path: "today.aiff")
        await wait(1)
        _ = try? await NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: .init())
        expect("opening Luna again listens, without the key", await until(3) { self.luna.awake && self.ear.isListening })
        expect("and what is said then is heard", await until(8) { self.luna.showsDay && self.luna.settled })

        try? report.write(to: folder.appending(path: "result.txt"), atomically: true, encoding: .utf8)
        NSApp.terminate(nil)
    }
}
