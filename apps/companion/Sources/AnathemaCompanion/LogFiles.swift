import Foundation

/// Where macOS keeps crash reports, and which of them are recent.
enum LogFiles {
    static let days = 7

    static func crashFolders(home: URL, system: URL = URL(fileURLWithPath: "/Library/Logs/DiagnosticReports")) -> [URL] {
        let mine = home.appendingPathComponent("Library/Logs/DiagnosticReports")
        return [mine, mine.appendingPathComponent("Retired"), system, system.appendingPathComponent("Retired")]
    }

    static let crashExtensions: Set<String> = ["ips", "crash", "panic", "diag", "spin", "hang"]

    /// Crash reports changed in the last seven days, newest first. A folder that cannot be read is skipped.
    static func crashReports(in folders: [URL], now: Date, fm: FileManager = .default) -> [URL] {
        let keys: [URLResourceKey] = [.contentModificationDateKey, .isRegularFileKey]
        var found: [(URL, Date)] = []
        for dir in folders {
            for u in (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])) ?? [] {
                guard crashExtensions.contains(u.pathExtension.lowercased()), let v = try? u.resourceValues(forKeys: Set(keys)),
                      v.isRegularFile == true, let at = v.contentModificationDate, now.timeIntervalSince(at) <= Double(days) * 86400 else { continue }
                found.append((u, at))
            }
        }
        return found.sorted { $0.1 == $1.1 ? $0.0.lastPathComponent < $1.0.lastPathComponent : $0.1 > $1.1 }.prefix(30).map(\.0)
    }
}
