// Hearing: the microphone is open only while the key is held, and speech becomes words on
// this Mac. Nothing is recorded or sent anywhere.

import AVFoundation
import Speech

@MainActor final class Ear {
    /// The sentence so far, and whether it is finished.
    var onWords: (String, Bool) -> Void = { _, _ in }
    var onTrouble: (String) -> Void = { _ in }
    /// How loud the voice is right now, 0 to 1. Read by the light on every frame.
    private(set) var level: Float = 0
    /// Names worth listening for, such as what is on the calendar.
    var names: [String] = []

    /// Set after a tap: with no key to let go of, the sentence ends at a pause.
    var endsByItself = false { didSet { lastNews = .now } }
    var isListening: Bool { session != nil }

    private let engine = AVAudioEngine()
    /// Opening a microphone can take a tenth of a second or more, so it never happens on the
    /// thread that draws the light.
    private let audio = DispatchQueue(label: "luna.microphone", qos: .userInteractive)
    private var session: Listening?
    private var format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true)!
    private var heard = ""
    private var voice = Voice()
    /// Which press is being listened to. Words from an earlier one are ignored.
    private var press = 0
    private var lastNews = ContinuousClock.now
    private static let locale = Locale(identifier: "en-US")

    /// Loads the recogniser ahead of time so the first word is not missed.
    func prepare() async {
        guard SpeechTranscriber.isAvailable else { return Log.note("speech unavailable") }
        _ = try? await AssetInventory.reserve(locale: Self.locale)
        let modules: [any SpeechModule] = [Listening.quick(Self.locale), Listening.accurate(Self.locale)]
        if let best = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: modules) { format = best }
        do {
            try await SpeechAnalyzer(modules: modules, options: Listening.options).prepareToAnalyze(in: format)
            Log.note("recogniser ready")
        } catch { Log.note("recogniser not ready", "\(error)") }
    }

    var permission: AVAuthorizationStatus { AVCaptureDevice.authorizationStatus(for: .audio) }
    var permissionInWords: String {
        switch permission {
        case .authorized: "allowed"
        case .notDetermined: "not asked yet"
        default: "denied"
        }
    }
    func ask() async { _ = await AVCaptureDevice.requestAccess(for: .audio) }

    func start() {
        guard session == nil, permission == .authorized || recording != nil else { return }
        press += 1
        (endsByItself, heard, lastNews, voice) = (false, "", .now, Voice())
        let press = press
        let listening = Listening(locale: Self.locale, names: names) { [weak self] words in self?.news(words, press) }
        session = listening
        if let recording { return play(recording, into: listening) }
        nonisolated(unsafe) let engine = engine
        let format = format
        audio.async { [weak self] in
            let began = ContinuousClock.now
            let microphone = engine.inputNode.outputFormat(forBus: 0)
            var problem: String?
            if microphone.sampleRate > 0, let converter = AVAudioConverter(from: microphone, to: format) {
                engine.inputNode.installTap(onBus: 0, bufferSize: 1024, format: microphone) { buffer, _ in
                    let loud = Self.loudness(buffer)
                    DispatchQueue.main.async { MainActor.assumeIsolated { self?.loud(loud) } }
                    if let converted = Self.convert(buffer, with: converter, to: format) { listening.feed(converted) }
                }
                do { try engine.start() } catch {
                    engine.inputNode.removeTap(onBus: 0)
                    problem = "The microphone would not start. Check the input in System Settings, Sound, then try again."
                }
            } else {
                problem = "I can’t find a microphone. Connect one, or type instead."
            }
            let took = (ContinuousClock.now - began) / .milliseconds(1)
            DispatchQueue.main.async { MainActor.assumeIsolated {
                Log.note(problem == nil ? "microphone open" : "microphone failed", "after \(Int(took)) ms")
                guard let self, let problem, self.press == press else { return }
                self.session = nil
                self.onTrouble(problem)
            } }
        }
    }

    private func loud(_ decibels: Float) {
        level = min(1, max(0, (decibels + 50) / 35))
        voice.hear(decibels)
    }

    private func news(_ words: String, _ from: Int) {
        guard from == press, voice.wasThere else { return }
        if words != heard { (heard, lastNews) = (words, .now) }
        onWords(words, false)
    }

    /// After a tap, ends the sentence at a real pause: no new words and no voice for a moment.
    /// Longer if nothing has been said yet. Returns whether it ended.
    func endIfQuiet() -> Bool {
        guard session != nil, endsByItself else { return false }
        if level > 0.2 && !heard.isEmpty { return false }
        guard ContinuousClock.now - lastNews > (heard.isEmpty ? .seconds(7) : .milliseconds(1300)) else { return false }
        Task { await finish() }
        return true
    }

    /// The key is up. If the voice is still going, a quarter of a second more is kept so the
    /// last word is not cut off; otherwise the sentence ends at once.
    func finish() async {
        guard let listening = session else { return }
        session = nil
        let press = press
        let deadline = ContinuousClock.now + .milliseconds(250)
        while level > 0.12, ContinuousClock.now < deadline { try? await Task.sleep(for: .milliseconds(20)) }
        stopMicrophone()
        let spoken = await listening.finish()
        let words = voice.wasThere ? spoken : ""
        guard press == self.press else { return } // the person has already begun again
        Log.note(words.isEmpty ? "heard nothing" : "heard a sentence", voice.summary)
        onWords(words, true)
    }

    /// Heard in place of the microphone, for checking and measuring Luna. Everything after
    /// the microphone is the real thing, in real time.
    var recording: URL?
    private var playing: Task<Void, Never>?

    private func play(_ url: URL, into listening: Listening) {
        guard let file = try? AVAudioFile(forReading: url), let converter = AVAudioConverter(from: file.processingFormat, to: format) else { return }
        let step = AVAudioFrameCount(file.processingFormat.sampleRate / 40)
        playing = Task {
            while !Task.isCancelled, let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: step), (try? file.read(into: buffer, frameCount: step)) != nil, buffer.frameLength > 0 {
                loud(Self.loudness(buffer))
                if let converted = Self.convert(buffer, with: converter, to: format) { listening.feed(converted) }
                try? await Task.sleep(for: .milliseconds(25))
            }
            level = 0
        }
    }

    func cancel() {
        guard let listening = session else { return }
        session = nil
        press += 1
        stopMicrophone()
        Task { _ = await listening.finish() }
    }

    private func stopMicrophone() {
        level = 0
        // Even asking the engine about its microphone makes macOS ask the person for
        // permission, so it is left alone unless it was opened.
        guard recording == nil else { playing?.cancel(); return }
        nonisolated(unsafe) let engine = engine
        audio.async {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
        }
    }

    private nonisolated static func loudness(_ buffer: AVAudioPCMBuffer) -> Float {
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return -90 }
        var sum: Float = 0
        for i in 0..<Int(buffer.frameLength) { sum += samples[i] * samples[i] }
        return 10 * log10(sum / Float(buffer.frameLength) + 1e-9)
    }

    private nonisolated static func convert(_ buffer: AVAudioPCMBuffer, with converter: AVAudioConverter, to format: AVAudioFormat) -> AVAudioPCMBuffer? {
        let room = AVAudioFrameCount(Double(buffer.frameLength) * format.sampleRate / buffer.format.sampleRate) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return nil }
        nonisolated(unsafe) var given = false
        nonisolated(unsafe) let source = buffer
        converter.convert(to: out, error: nil) { _, status in
            if given { status.pointee = .noDataNow; return nil }
            given = true
            status.pointee = .haveData
            return source
        }
        return out.frameLength > 0 ? out : nil
    }
}

/// One held key's worth of listening.
///
/// Two recognisers hear the same audio. One is quick and shows each word as it is said, but
/// can drop the last one; the other is accurate but speaks up only about once a second. The
/// quick one fills the screen, and the accurate one has the final say.
final class Listening: @unchecked Sendable {
    static let options = SpeechAnalyzer.Options(priority: .userInitiated, modelRetention: .processLifetime)
    static func quick(_ locale: Locale) -> DictationTranscriber {
        DictationTranscriber(locale: locale, contentHints: [.shortForm], transcriptionOptions: [.punctuation], reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: [])
    }
    static func accurate(_ locale: Locale) -> SpeechTranscriber {
        SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
    }

    private let feedIn: AsyncStream<AnalyzerInput>.Continuation
    private let analyzer: SpeechAnalyzer
    private let showing: Task<String, Never>
    private let deciding: Task<String, Never>
    private let starting: Task<Void, Never>

    init(locale: Locale, names: [String], onWords: @escaping @MainActor (String) -> Void) {
        let quick = Self.quick(locale), accurate = Self.accurate(locale)
        let analyzer = SpeechAnalyzer(modules: [quick, accurate], options: Self.options)
        let (stream, feedIn) = AsyncStream.makeStream(of: AnalyzerInput.self)
        self.analyzer = analyzer
        self.feedIn = feedIn
        showing = Task {
            var heard = Sentence()
            do {
                for try await result in quick.results {
                    let words = heard.add(String(result.text.characters), settled: result.isFinal)
                    await MainActor.run { onWords(words) }
                }
            } catch {}
            return heard.text
        }
        deciding = Task {
            var heard = Sentence()
            do { for try await result in accurate.results { _ = heard.add(String(result.text.characters), settled: result.isFinal) } } catch {}
            return heard.text
        }
        starting = Task {
            if !names.isEmpty {
                let context = AnalysisContext()
                context.contextualStrings[.general] = names
                try? await analyzer.setContext(context)
            }
            try? await analyzer.start(inputSequence: stream)
        }
    }

    func feed(_ buffer: AVAudioPCMBuffer) { feedIn.yield(AnalyzerInput(buffer: buffer)) }

    func finish() async -> String {
        feedIn.finish()
        await starting.value
        try? await analyzer.finalizeAndFinishThroughEndOfInput()
        let accurate = await deciding.value
        return accurate.isEmpty ? await showing.value : accurate
    }
}

/// Whether anyone spoke. Given silence, a recogniser will sometimes invent a word, and an
/// invented "yes" could send something. So words count only if there was a voice: clearly
/// loud, or clearly louder than the room.
private struct Voice {
    private var quietest: Float = 0, loudest: Float = -90
    mutating func hear(_ decibels: Float) { (quietest, loudest) = (min(quietest, decibels), max(loudest, decibels)) }
    var wasThere: Bool { loudest > -32 || (loudest > -50 && loudest - quietest > 10) }
    var summary: String { "loudest \(Int(loudest)) dB, quietest \(Int(quietest)) dB" }
}

/// A sentence as it settles: finished pieces, then the piece still being guessed.
private struct Sentence {
    private var settled = ""
    private var guess = ""
    var text: String { (settled + guess).trimmingCharacters(in: .whitespaces) }
    mutating func add(_ words: String, settled isFinal: Bool) -> String {
        if isFinal { settled += words; guess = "" } else { guess = words }
        return text
    }
}
