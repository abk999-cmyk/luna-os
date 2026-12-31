// A small record of what happened and why, for when something goes wrong on a real Mac.
// It holds states and reasons only. Never what was said, typed or shown.
//
// ~/Library/Application Support/Luna/log.txt

import Foundation

enum Log {
    static let folder = ProcessInfo.processInfo.environment["LUNA_HOME"].map { URL(filePath: $0) } ?? URL.applicationSupportDirectory.appending(path: "Luna")
    private static let queue = DispatchQueue(label: "luna.log", qos: .utility)
    private static let file = folder.appending(path: "log.txt")

    /// Waits until everything noted so far is in the file.
    static func finish() { queue.sync {} }

    static func note(_ what: String, _ why: String = "") {
        let line = "\(Date.now.formatted(.iso8601.time(includingFractionalSeconds: true)))  \(what)\(why.isEmpty ? "" : ": \(why)")\n"
        queue.async {
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            guard let handle = try? FileHandle(forWritingTo: file) else { return (try? Data(line.utf8).write(to: file)) ?? () }
            defer { try? handle.close() }
            if let size = try? handle.seekToEnd(), size > 200_000 { try? handle.truncate(atOffset: 0) } // recent history is enough
            try? handle.write(contentsOf: Data(line.utf8))
        }
    }
}
