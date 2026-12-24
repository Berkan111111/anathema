import Foundation

enum DesktopFile {
    /// "Name 2026-12-23.ext" in `folder`, with a number after it when that is taken. Nothing is overwritten.
    static func free(_ folder: URL, _ name: String, _ ext: String, date: Date, calendar: Calendar = Calendar(identifier: .gregorian),
                     fm: FileManager = .default) -> URL {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        let base = String(format: "%@ %04d-%02d-%02d", name, c.year ?? 0, c.month ?? 0, c.day ?? 0)
        var url = folder.appendingPathComponent("\(base).\(ext)")
        var n = 2
        while fm.fileExists(atPath: url.path) {
            url = folder.appendingPathComponent("\(base) \(n).\(ext)")
            n += 1
        }
        return url
    }
}
