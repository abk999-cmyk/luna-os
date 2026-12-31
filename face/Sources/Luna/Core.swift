// The other end of the line: starts the Rust core and talks to it in JSON lines.

import Foundation

enum Value: Decodable, Equatable {
    case text(String), flag(Bool), other
    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let s = try? c.decode(String.self) { self = .text(s) } else if let b = try? c.decode(Bool.self) { self = .flag(b) } else { self = .other }
    }
}

struct Patch: Decodable {
    let op: String
    let id: String
    let kind: String?
    let props: [String: Value]?
    let parent: String?
    let at: Int?
    enum CodingKeys: String, CodingKey { case op, id, kind, props, at, parent = "in" }
}

struct Glance: Decodable, Equatable {
    let title: String
    let from: String
    let to: String?
    let note: String?
}

struct Moment: Decodable, Equatable {
    let label: String
    let on: Bool
    let locked: Bool
}

struct Hold: Decodable, Equatable {
    let title: String
    let fields: [[String]]
    let body: [String]
    let yes: String
    let no: String
    let practice: Bool
}

struct Event: Decodable {
    let e: String
    let state: String?
    let text: String?
    let done: Bool?
    let glance: Glance?
    let soft: Bool?
    let id: String?
    let patch: Patch?
    let list: [Moment]?
    let hold: Hold?
    let number: Int?
    let more: Int?
    let yes: Bool?
}

final class Core {
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private var buffer = Data()

    /// `live` uses the real model; otherwise the core plays its recording.
    init(live: Bool, onEvent: @escaping @MainActor (Event) -> Void, onGone: @escaping @MainActor () -> Void) {
        process.executableURL = Bundle.main.executableURL!.deletingLastPathComponent().appending(path: "luna-core")
        process.arguments = ["serve"]
        var environment = ProcessInfo.processInfo.environment
        environment["LUNA_MODEL_LIVE"] = live ? "1" : "0"
        if live { // the recording always plays the same week
            environment["LUNA_TODAY"] = RealCalendar.today
            environment["LUNA_NAME"] = NSFullUserName().split(separator: " ").first.map(String.init)
        }
        process.environment = environment
        process.standardInput = input
        process.standardOutput = output
        output.fileHandleForReading.readabilityHandler = { [weak self] handle in
            guard let self else { return }
            let data = handle.availableData
            if data.isEmpty { handle.readabilityHandler = nil; return }
            buffer.append(data)
            var events: [Event] = []
            while let end = buffer.firstIndex(of: 10) {
                if let event = try? JSONDecoder().decode(Event.self, from: buffer[buffer.startIndex..<end]) { events.append(event) }
                buffer.removeSubrange(buffer.startIndex...end)
            }
            let batch = events
            DispatchQueue.main.async { MainActor.assumeIsolated { batch.forEach(onEvent) } }
        }
        process.terminationHandler = { _ in DispatchQueue.main.async { MainActor.assumeIsolated { onGone() } } }
        signal(SIGPIPE, SIG_IGN)
        do { try process.run() } catch { DispatchQueue.main.async { MainActor.assumeIsolated { onGone() } } }
    }

    func send(_ command: [String: Any]) {
        guard process.isRunning, var line = try? JSONSerialization.data(withJSONObject: command) else { return }
        line.append(10)
        try? input.fileHandleForWriting.write(contentsOf: line)
    }

    func stop() {
        process.terminationHandler = nil
        send(["c": "quit"])
    }
}
