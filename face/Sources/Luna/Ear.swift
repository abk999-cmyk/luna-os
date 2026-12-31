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

    private let engine = AVAudioEngine()
    private var session: Listening?
    private var format: AVAudioFormat?
    private static let locale = Locale(identifier: "en-US")

    /// Loads the recogniser ahead of time so the first word is not missed.
    func prepare() async {
        guard SpeechTranscriber.isAvailable else { return onTrouble("This Mac cannot turn speech into words. Tap right Command to type instead.") }
        let modules: [any SpeechModule] = [Listening.quick(Self.locale), Listening.accurate(Self.locale)]
        format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: modules)
        try? await SpeechAnalyzer(modules: modules, options: Listening.options).prepareToAnalyze(in: format)
    }

    var allowed: Bool { AVCaptureDevice.authorizationStatus(for: .audio) == .authorized }
    func ask() async -> Bool { await AVCaptureDevice.requestAccess(for: .audio) }

    func start() {
        guard session == nil else { return }
        guard allowed else { return onTrouble("I need the microphone. Allow Luna in System Settings, Privacy, Microphone.") }
        guard let format else { return onTrouble("One moment, I am still waking up.") }
        let microphone = engine.inputNode.outputFormat(forBus: 0)
        guard microphone.sampleRate > 0, let converter = AVAudioConverter(from: microphone, to: format) else { return onTrouble("I cannot find a microphone.") }

        let listening = Listening(locale: Self.locale, names: names) { [weak self] words in self?.onWords(words, false) }
        session = listening
        engine.inputNode.installTap(onBus: 0, bufferSize: 1024, format: microphone) { [weak self] buffer, _ in
            let loud = Self.loudness(buffer)
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.level = loud } }
            if let converted = Self.convert(buffer, with: converter, to: format) { listening.feed(converted) }
        }
        do { try engine.start() } catch {
            stopMicrophone()
            session = nil
            onTrouble("The microphone would not start.")
        }
    }

    /// The key is up. If the voice is still going, a quarter of a second more is kept so the
    /// last word is not cut off; otherwise the sentence ends at once.
    func finish() async {
        guard let listening = session else { return }
        session = nil
        let deadline = ContinuousClock.now + .milliseconds(250)
        while level > 0.12, ContinuousClock.now < deadline { try? await Task.sleep(for: .milliseconds(20)) }
        stopMicrophone()
        onWords(await listening.finish(), true)
    }

    /// Hears a recording instead of the microphone, in real time and through the same path.
    /// For measuring only.
    func hear(recording url: URL, released: () -> Void) async {
        guard let format, let file = try? AVAudioFile(forReading: url), let converter = AVAudioConverter(from: file.processingFormat, to: format) else { return }
        let listening = Listening(locale: Self.locale, names: names) { [weak self] words in self?.onWords(words, false) }
        let step = AVAudioFrameCount(file.processingFormat.sampleRate / 40)
        while let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: step), (try? file.read(into: buffer, frameCount: step)) != nil, buffer.frameLength > 0 {
            level = Self.loudness(buffer)
            if let converted = Self.convert(buffer, with: converter, to: format) { listening.feed(converted) }
            try? await Task.sleep(for: .milliseconds(25))
        }
        level = 0
        released()
        onWords(await listening.finish(), true)
    }

    func cancel() {
        guard let listening = session else { return }
        session = nil
        stopMicrophone()
        Task { _ = await listening.finish() }
    }

    private func stopMicrophone() {
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        engine.prepare()
        level = 0
    }

    private nonisolated static func loudness(_ buffer: AVAudioPCMBuffer) -> Float {
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
        var sum: Float = 0
        for i in 0..<Int(buffer.frameLength) { sum += samples[i] * samples[i] }
        let decibels = 10 * log10(sum / Float(buffer.frameLength) + 1e-9)
        return min(1, max(0, (decibels + 50) / 35))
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
