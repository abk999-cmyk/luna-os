// Two soft tones, made here from sine waves: one when something is done, and one that turns
// upward, like a question, when Luna needs a yes.
//
// There is none for "I am listening". The light already answers the key within a few frames,
// and a tone at that moment would do harm: the microphone would hear it, headphones garble
// sound while their microphone opens, and right Command is also half of a shortcut, so it
// would sound every time you copy something.

import AVFoundation

enum Tone: CaseIterable {
    case done, needsYes

    /// Which notes, in hertz, and when each one starts.
    private var notes: [(at: Double, pitch: Double)] {
        switch self {
        case .done: [(0, 440), (0, 659.3)]
        case .needsYes: [(0, 440), (0.055, 587.3)]
        }
    }

    private static let rate = 44100.0
    private static let length = 0.145

    /// A few thousand samples, struck softly and gone again. It starts and ends at silence.
    var samples: [Int16] {
        (0..<Int(Self.rate * Self.length)).map { i in
            let now = Double(i) / Self.rate
            let sum = notes.filter { $0.at <= now }.reduce(0.0) { sum, note in
                let age = now - note.at, turn = 2 * Double.pi * note.pitch * age
                return sum + min(1, age / 0.008) * exp(-age / 0.045) * (sin(turn) + 0.18 * sin(2 * turn))
            }
            return Int16(sum * 0.07 * min(1, (Self.length - now) / 0.03) * Double(Int16.max))
        }
    }

    /// The samples as a sound file that never touches the disk.
    var file: Data {
        func bytes<N: FixedWidthInteger>(_ n: N) -> Data { withUnsafeBytes(of: n.littleEndian) { Data($0) } }
        let sound = samples.reduce(into: Data()) { $0 += bytes($1) }
        let format = bytes(UInt32(16)) + bytes(UInt16(1)) + bytes(UInt16(1)) + bytes(UInt32(Self.rate)) + bytes(UInt32(Self.rate) * 2) + bytes(UInt16(2)) + bytes(UInt16(16))
        return Data("RIFF".utf8) + bytes(UInt32(36 + sound.count)) + Data("WAVEfmt ".utf8) + format + Data("data".utf8) + bytes(UInt32(sound.count)) + sound
    }
}

/// Plays the tones at the Mac's own volume. Waking the speakers can take a moment, so it is
/// never done where it could hold up a frame.
final class Chime {
    private let players = Dictionary(uniqueKeysWithValues: Tone.allCases.compactMap { tone in (try? AVAudioPlayer(data: tone.file)).map { (tone, $0) } })
    private let queue = DispatchQueue(label: "luna.chime", qos: .userInitiated)
    func play(_ tone: Tone) { queue.async { [players] in players[tone]?.play() } }
}
