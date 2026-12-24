import CoreText
import XCTest
@testable import AnathemaUI
@testable import Anathema

final class FontTests: XCTestCase {
    override class func setUp() { AppFonts.register() }

    func width(_ text: String, _ font: CTFont) -> Double {
        let s = NSAttributedString(string: text, attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font])
        return CTLineGetTypographicBounds(CTLineCreateWithAttributedString(s), nil, nil, nil)
    }

    func glyphCount(_ text: String, _ font: CTFont) -> Int {
        let s = NSAttributedString(string: text, attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font])
        return CTLineGetGlyphCount(CTLineCreateWithAttributedString(s))
    }

    func testGaramondIsCondensedTo80Percent() throws {
        let sample = "Anathema boots macOS 27 on a regular PC."
        let plain = try XCTUnwrap(AppFonts.serifCT(40, condensed: false))
        let squeezed = try XCTUnwrap(AppFonts.serifCT(40))
        XCTAssertEqual(CTFontCopyFamilyName(plain) as String, "EB Garamond")
        let ratio = width(sample, squeezed) / width(sample, plain)
        XCTAssertEqual(ratio, 0.8, accuracy: 0.008, "ratio \(ratio)")
    }

    func testGreekFallsBackToTheGreekFileAndIsCondensedToo() throws {
        let greek = "\u{3B1}\u{3B2}\u{3B3}\u{39B}"
        let plain = try XCTUnwrap(AppFonts.serifCT(40, condensed: false))
        let squeezed = try XCTUnwrap(AppFonts.serifCT(40))
        let w = width(greek, plain)
        XCTAssertGreaterThan(w, 40, "the glyphs come from a real font, not .notdef")
        XCTAssertEqual(width(greek, squeezed) / w, 0.8, accuracy: 0.008)
        // the Latin file alone has no Greek
        let latinOnly = try XCTUnwrap(AppFonts.make("EBGaramond", 40))
        var glyphs = [CGGlyph](repeating: 0, count: 1)
        var ch: UniChar = 0x3B1
        XCTAssertFalse(CTFontGetGlyphsForCharacters(latinOnly, &ch, &glyphs, 1))
        XCTAssertTrue(CTFontGetGlyphsForCharacters(try XCTUnwrap(AppFonts.make("EBGaramond-Greek", 40)), &ch, &glyphs, 1))
    }

    func testPixelifyHasLigaturesOff() throws {
        let off = try XCTUnwrap(AppFonts.pixelCT(30))
        XCTAssertEqual(glyphCount("fi fl ffi", off), 9, "one glyph per character")
        XCTAssertEqual(CTFontCopyFamilyName(off) as String, "Pixelify Sans")
        let on = try XCTUnwrap(AppFonts.make("PixelifySans-600", 30))
        XCTAssertLessThan(glyphCount("fi fl ffi", on), 9, "control: the font does ligate when left alone")
    }

    func testAllSixFontsLoad() {
        for f in ["Piazzolla-Regular", "Piazzolla-SemiBold", "PixelifySans-600", "EBGaramond", "EBGaramond-Greek", "MartianMono"] {
            XCTAssertNotNil(AppFonts.make(f, 12), f)
        }
        XCTAssertTrue(AppFonts.allLoaded)
    }

    func testPeopleReadPiazzolla() throws {
        let regular = try XCTUnwrap(AppFonts.textCT(16))
        let bold = try XCTUnwrap(AppFonts.textCT(16, bold: true))
        XCTAssertEqual(CTFontCopyFamilyName(regular) as String, "Piazzolla")
        XCTAssertEqual(CTFontCopyPostScriptName(regular) as String, "Piazzolla-Regular")
        XCTAssertEqual(CTFontCopyPostScriptName(bold) as String, "Piazzolla-SemiBold")
        // Latin Extended, Greek and Cyrillic names render in our face, not in a fallback
        for text in ["\u{141}\u{F3}d\u{17A}", "\u{3B1}\u{3B2}", "\u{414}\u{438}"] {
            var chars = Array(text.utf16)
            var glyphs = [CGGlyph](repeating: 0, count: chars.count)
            XCTAssertTrue(CTFontGetGlyphsForCharacters(regular, &chars, &glyphs, chars.count), text)
        }
    }

    func testOnlyHeadlinesAreGaramondAndNothingIsSmallerThanTheSystemText() {
        XCTAssertEqual(AppFonts.headlineSize, 30)
        XCTAssertGreaterThanOrEqual(VoiceStyle.state.size, AppFonts.headlineSize)
        for style in [VoiceStyle.item, .title, .body, .small] {
            XCTAssertLessThan(style.size, AppFonts.headlineSize)
            XCTAssertGreaterThanOrEqual(style.size, AppFonts.smallest)
        }
        for size in [14, 16, 18, 19, 21, 23] as [CGFloat] {
            XCTAssertGreaterThanOrEqual(AppFonts.readingSize(size), AppFonts.smallest)
        }
    }
}
