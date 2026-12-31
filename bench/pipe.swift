// Measures what it costs to keep the core and the face in separate processes.
//
// A Swift program (standing in for the face) starts the Rust core, talks to it over a
// pipe in JSON lines, and parses every event the way a real face would. The recorded
// model is played with no waiting, so what is measured is the plumbing alone.
//
//   cargo build --release --manifest-path core/Cargo.toml
//   swiftc -O bench/pipe.swift -o core/target/pipe && core/target/pipe

import Foundation

let corePath = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "core/target/release/luna-core"

final class Core {
    private let process = Process()
    private let toCore = Pipe()
    private let fromCore = Pipe()
    private var buffer = Data()

    init() {
        process.executableURL = URL(fileURLWithPath: corePath)
        process.arguments = ["serve"]
        process.environment = ["LUNA_PACE": "0"]
        process.standardInput = toCore
        process.standardOutput = fromCore
        do { try process.run() } catch { fatalError("could not start \(corePath): \(error)") }
    }

    func send(_ json: String) {
        toCore.fileHandleForWriting.write(Data((json + "\n").utf8))
    }

    /// Reads and parses events until one of the wanted kind arrives.
    @discardableResult
    func wait(for kind: String) -> [String: Any] {
        while true {
            while let newline = buffer.firstIndex(of: 10) {
                let line = buffer.subdata(in: buffer.startIndex..<newline)
                buffer.removeSubrange(buffer.startIndex...newline)
                guard let event = try? JSONSerialization.jsonObject(with: line) as? [String: Any] else { fatalError("not JSON: \(line)") }
                if event["e"] as? String == kind { return event }
            }
            let more = fromCore.fileHandleForReading.availableData
            if more.isEmpty { fatalError("the core went away") }
            buffer.append(more)
        }
    }

    func quit() {
        send(#"{"c":"quit"}"#)
        // Keep reading until the core closes its end: a core with events still to write
        // cannot exit while nobody is reading them.
        while !fromCore.fileHandleForReading.availableData.isEmpty {}
        process.waitUntilExit()
    }
}

func micros(_ work: () -> Void) -> Double {
    let start = DispatchTime.now().uptimeNanoseconds
    work()
    return Double(DispatchTime.now().uptimeNanoseconds - start) / 1000
}

func report(_ name: String, _ times: [Double]) {
    let sorted = times.sorted()
    let at = { (p: Double) in sorted[min(sorted.count - 1, Int(Double(sorted.count) * p))] }
    let pad = name.padding(toLength: 46, withPad: " ", startingAt: 0)
    print(pad + String(format: "%9.1f %9.1f %9.1f", at(0.5), at(0.99), sorted.last!))
}

// 1. Starting the core from nothing, until it says it is ready.
var cold: [Double] = []
// 2. Half a sentence in, first content out, across the pipe.
var first: [Double] = []
for _ in 0..<40 {
    var core: Core!
    cold.append(micros { core = Core(); core.wait(for: "ready") })
    first.append(micros { core.send(#"{"c":"hear","text":"What's on my plate","done":false}"#); core.wait(for: "patch") })
    core.quit()
}

// 3. A tap: command out, every resulting event read and parsed, until the timeline updates.
let core = Core()
core.wait(for: "ready")
core.send(#"{"c":"hear","text":"What's on my plate today?","done":true}"#)
core.wait(for: "patch")
var tap: [Double] = []
for i in 0..<2000 {
    let done = i % 2 == 0
    tap.append(micros {
        core.send(#"{"c":"touch","verb":"tasks.set_done","args":{"id":"t-deck","done":\#(done)}}"#)
        core.wait(for: "moments")
    })
}

// 4. A whole model turn with the model's waits removed: find, check, move, hold, yes, send.
var turn: [Double] = []
for _ in 0..<200 {
    turn.append(micros {
        core.send(#"{"c":"hear","text":"Move the dentist to Friday and tell them","done":true}"#)
        core.wait(for: "hold")
        core.send(#"{"c":"answer","yes":true}"#)
        core.wait(for: "held")
        core.wait(for: "moments")
    })
    core.send(#"{"c":"back"}"#) // the message was sent, so undoing offers a correction: decline it
    core.wait(for: "hold")
    core.send(#"{"c":"answer","yes":false}"#)
    core.wait(for: "held")
}
core.quit()

print("Swift face ↔ Rust core over a pipe, times in microseconds (1000 µs = 1 ms)")
print("One frame at 120 frames a second is 8333 µs.\n")
print("".padding(toLength: 46, withPad: " ", startingAt: 0) + "   median       p99     worst")
report("start the core from nothing", cold)
report("half a sentence → first content", first)
report("tap a task → screen updated", tap)
report("model turn, model waits removed", turn)
