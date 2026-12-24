import Foundation

/// A plain zip file (no zip64: what goes in is a few logs, capped in size), written here so the app runs no other program.
enum Zip {
    private static let table: [UInt32] = (0..<256).map { i in
        (0..<8).reduce(UInt32(i)) { c, _ in c & 1 == 1 ? 0xedb8_8320 ^ (c >> 1) : c >> 1 }
    }

    static func crc32(_ data: Data) -> UInt32 {
        ~data.reduce(~UInt32(0)) { table[Int(($0 ^ UInt32($1)) & 0xff)] ^ ($0 >> 8) }
    }

    static func make(_ files: [(name: String, data: Data)], date: Date, calendar: Calendar = .current) -> Data {
        let c = calendar.dateComponents([.year, .month, .day, .hour, .minute, .second], from: date)
        let day = UInt16(max(0, (c.year ?? 1980) - 1980) << 9 | (c.month ?? 1) << 5 | (c.day ?? 1))
        let time = UInt16((c.hour ?? 0) << 11 | (c.minute ?? 0) << 5 | (c.second ?? 0) / 2)
        var out = Data(), index = Data()
        func put<T: FixedWidthInteger>(_ v: T, into d: inout Data) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
        for f in files {
            let name = Data(f.name.utf8)
            let packed = (try? (f.data as NSData).compressed(using: .zlib)) as Data?
            let small = packed.map { $0.count < f.data.count } ?? false
            let body = small ? packed! : f.data
            // version 20, names are UTF-8, deflate or stored, time, date, checksum and sizes
            var common = Data()
            for v in [UInt16(20), 0x0800, small ? 8 : 0, time, day] { put(v, into: &common) }
            for v in [crc32(f.data), UInt32(body.count), UInt32(f.data.count)] { put(v, into: &common) }
            put(UInt16(name.count), into: &common)
            put(UInt16(0), into: &common)
            let offset = UInt32(out.count)
            put(UInt32(0x0403_4b50), into: &out)
            out += common; out += name; out += body
            put(UInt32(0x0201_4b50), into: &index)
            put(UInt16(20), into: &index)
            index += common
            // comment length, disk, internal and external attributes
            put(UInt16(0), into: &index); put(UInt16(0), into: &index); put(UInt16(0), into: &index); put(UInt32(0), into: &index)
            put(offset, into: &index)
            index += name
        }
        let start = UInt32(out.count)
        out += index
        put(UInt32(0x0605_4b50), into: &out)
        for v in [UInt16(0), 0, UInt16(files.count), UInt16(files.count)] { put(v, into: &out) }
        put(UInt32(index.count), into: &out)
        put(start, into: &out)
        put(UInt16(0), into: &out)
        return out
    }
}
