import CoreText
import SwiftUI

/// Piazzolla, "what the computer says" (DESIGN.md 2.3).
public enum SysStyle {
    case brand, caption, button, body, label, small

    public var size: CGFloat {
        switch self {
        case .brand: return 21
        case .caption: return 18
        case .button: return 17
        case .body: return 16
        case .label: return 15
        case .small: return 14
        }
    }
}

/// "What we say": headline, lead and state in EB Garamond Cond, the smaller ones in Piazzolla.
public enum VoiceStyle {
    case headline, lead, state, item, title, body, small

    public var size: CGFloat {
        switch self {
        case .headline: return 52
        case .lead: return 34
        case .state: return 30
        case .item: return 19
        case .title: return 18
        case .body: return 16
        case .small: return 15
        }
    }

    /// Line height: `round(size x 1.17)` for Garamond headlines, `round(size x 1.35)` for Piazzolla.
    public var lineHeight: CGFloat { (size * (size < AppFonts.headlineSize ? 1.35 : 1.17)).rounded() }
}

enum TypeMetrics {
    /// The font's own line height, so the extra spacing needed for the designed one can be worked out.
    @MainActor private static var natural: [CGFloat: CGFloat] = [:]

    @MainActor static func naturalHeight(_ size: CGFloat) -> CGFloat {
        if let h = natural[size] { return h }
        guard let f = size < AppFonts.headlineSize ? AppFonts.textCT(size) : AppFonts.serifCT(size) else { return size * 1.3 }
        let h = CTFontGetAscent(f) + CTFontGetDescent(f) + CTFontGetLeading(f)
        natural[size] = h
        return h
    }
}

extension View {
    public func sys(_ style: SysStyle, bold: Bool = false, color: Color = Theme.ink) -> some View {
        font(AppFonts.sys(style.size, bold: bold)).foregroundColor(color)
    }

    @MainActor public func voice(_ style: VoiceStyle, color: Color = Theme.ink) -> some View {
        font(style.size < AppFonts.headlineSize ? AppFonts.sys(style.size) : AppFonts.serif(style.size)).foregroundColor(color)
            .lineSpacing(style.lineHeight - TypeMetrics.naturalHeight(style.size))
    }

    /// The old kit's calls, by point size, still used by apps/companion.
    public func sysText(_ size: CGFloat = 15, bold: Bool = false, color: Color = Theme.ink) -> some View {
        font(AppFonts.sys(size, bold: bold)).foregroundColor(color)
    }

    public func voice(_ size: CGFloat = 21, color: Color = Theme.ink) -> some View {
        font(AppFonts.serif(size)).foregroundColor(color)
    }

    /// Martian Mono, 12 unless a caller asks.
    public func machine(_ size: CGFloat = 12, color: Color = Theme.ink2) -> some View {
        font(AppFonts.mono(size)).foregroundColor(color)
    }
}
