//! Objective-C metadata of the input image: the method lists of its classes, metaclasses and
//! categories give each method IMP's type encoding. x86 code (objc_msgSend in libobjc, AppKit
//! calling an override) enters those IMPs with the SysV convention; where the encoding has
//! structs or many arguments the plain register mapping is wrong, so those entries are
//! marshalled by signature instead.

use crate::macho::{cstr, Macho};
use std::collections::BTreeMap;

fn sects<'a>(m: &'a Macho, name: &'a str) -> impl Iterator<Item = &'a crate::macho::Sect> + 'a {
    m.segs.iter().flat_map(|s| s.sects.iter()).filter(move |s| s.name == name)
}

fn types_at(m: &Macho, a: u64) -> Option<String> {
    let o = m.off_of(a)?;
    let s = cstr(&m.data, o);
    if s.is_empty() { None } else { Some(s) }
}

fn method_list(m: &Macho, ml: u64, out: &mut BTreeMap<u64, String>) {
    if ml == 0 {
        return;
    }
    let (Some(flags), Some(count)) = (m.r32(ml), m.r32(ml + 4)) else { return };
    let entsize = (flags & 0xfffc) as u64;
    let relative = flags & 0x8000_0000 != 0;
    if count > 100_000 || entsize == 0 {
        return;
    }
    for i in 0..count as u64 {
        let e = ml + 8 + i * entsize;
        let (types, imp) = if relative {
            let rel = |f: u64| m.r32(f).map(|v| (f as i64 + v as i32 as i64) as u64);
            (rel(e + 4), rel(e + 8))
        } else {
            (m.ptr_at(e + 8), m.ptr_at(e + 16))
        };
        if let (Some(t), Some(imp)) = (types, imp) {
            if imp == 0 {
                continue;
            }
            if let Some(enc) = types_at(m, t) {
                out.insert(imp, enc);
            }
        }
    }
}

fn class(m: &Macho, cls: u64, out: &mut BTreeMap<u64, String>) {
    let Some(data) = m.ptr_at(cls + 32) else { return };
    let ro = data & !7;
    if let Some(ml) = m.ptr_at(ro + 32) {
        method_list(m, ml, out);
    }
}

/// IMP address -> method type encoding, for every method defined in the image.
pub fn method_types(m: &Macho) -> BTreeMap<u64, String> {
    let mut out = BTreeMap::new();
    for s in sects(m, "__objc_classlist").chain(sects(m, "__objc_nlclslist")) {
        for k in 0..s.size / 8 {
            let Some(c) = m.ptr_at(s.addr + 8 * k) else { continue };
            class(m, c, &mut out);
            if let Some(meta) = m.ptr_at(c) {
                class(m, meta, &mut out);
            }
        }
    }
    for s in sects(m, "__objc_catlist").chain(sects(m, "__objc_nlcatlist")) {
        for k in 0..s.size / 8 {
            let Some(cat) = m.ptr_at(s.addr + 8 * k) else { continue };
            for off in [16, 24] {
                if let Some(ml) = m.ptr_at(cat + off) {
                    method_list(m, ml, &mut out);
                }
            }
        }
    }
    out
}

/// Does entering a function of this encoding from SysV need signature-driven marshalling?
/// Structs/unions anywhere, long double, or more arguments than both ABIs keep in registers.
pub fn needs_typed(enc: &str) -> bool {
    if enc.contains('{') || enc.contains('(') || enc.contains('D') {
        return true;
    }
    // count arguments: each type starts after the previous one's frame offset digits
    let mut n = 0;
    let b = enc.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            n += 1;
            continue;
        }
        if c == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
        }
        i += 1;
    }
    // n counts the return's total size plus one offset per argument (self and _cmd included)
    n > 1 + 6
}

/// The signature of the block descriptor at `d` (BLOCK_HAS_SIGNATURE): `{reserved, size, [copy, dispose,] signature}`.
/// Whether copy and dispose are there is in the block's flags, which a stack block sets in code, so both places are
/// tried; a helper pointer is code, never a string with a block's own `@?0` in it.
fn descriptor_sig(m: &Macho, d: u64) -> Option<String> {
    if m.r64(d)? != 0 || !(16..=1 << 16).contains(&m.r64(d + 8)?) {
        return None;
    }
    [16, 32].iter().find_map(|o| {
        let s = types_at(m, m.ptr_at(d + o)?)?;
        // the return type, its size, then the block itself as argument 0
        let at = s.find("@?0")?;
        (at > 0 && s.as_bytes()[at - 1].is_ascii_digit() && s.is_ascii()).then_some(s)
    })
}

/// invoke function -> signature, for the blocks of the image whose descriptor has one. x86 code (AppKit calling an
/// NSImage drawing handler) calls `invoke` with the SysV convention, which differs for a struct by value (an NSRect:
/// memory on x86_64, d0..d3 on arm64), so these get typed entries like methods. Global blocks are found in data by
/// their layout `{isa = _NSConcreteGlobalBlock, flags, reserved, invoke, descriptor}`; stack blocks by the code that
/// fills one: `invoke` and `descriptor` stored next to each other (offsets 16 and 24 of the literal), each an address
/// made with adr or adrp+add.
pub fn block_types(m: &Macho, starts: &dyn Fn(u64) -> bool, insns: &mut dyn Iterator<Item = (u64, &crate::decode::Insn)>) -> BTreeMap<u64, String> {
    use crate::decode::{Addr, Insn, Mode};
    let mut out = BTreeMap::new();
    let mut add = |out: &mut BTreeMap<u64, String>, inv: u64, d: u64| {
        if starts(inv) {
            if let Some(s) = descriptor_sig(m, d) {
                out.entry(inv).or_insert(s);
            }
        }
    };
    for (&a, f) in &m.fixups {
        if let crate::macho::Fixup::Bind { import, .. } = f {
            if m.imports[*import].name == "__NSConcreteGlobalBlock" && m.r32(a + 8).is_some_and(|fl| fl & 1 << 30 != 0) {
                if let (Some(inv), Some(d)) = (m.ptr_at(a + 16), m.ptr_at(a + 24)) {
                    add(&mut out, inv, d);
                }
            }
        }
    }
    // what each register holds, as far as adr / adrp / add show it; stores of known addresses by (base, offset)
    let mut val = [None::<u64>; 33];
    let mut stored: Vec<(u8, i64, u64)> = vec![];
    for (a, ins) in insns {
        if starts(a) {
            val = [None; 33];
            stored.clear();
        }
        let get = |val: &[Option<u64>; 33], r: u8| if (r as usize) < val.len() { val[r as usize] } else { None };
        let put = |rn: u8, off: i64, v: Option<u64>, out: &mut BTreeMap<u64, String>, stored: &mut Vec<(u8, i64, u64)>| {
            stored.retain(|s| !(s.0 == rn && s.1 == off));
            let Some(v) = v else { return };
            for &(_, o, w) in stored.iter().filter(|s| s.0 == rn) {
                if o == off - 8 {
                    add(out, w, v);
                } else if o == off + 8 {
                    add(out, v, w);
                }
            }
            if stored.len() >= 64 {
                stored.remove(0);
            }
            stored.push((rn, off, v));
        };
        match *ins {
            Insn::Adrp { rd, imm } => {
                if (rd as usize) < val.len() {
                    val[rd as usize] = Some(((a & !0xfff) as i64 + imm) as u64)
                }
            }
            Insn::Adr { rd, imm } => {
                if (rd as usize) < val.len() {
                    val[rd as usize] = Some((a as i64 + imm) as u64)
                }
            }
            Insn::AddSubImm { sf: true, sub: false, set: false, rd, rn, imm } => {
                let v = get(&val, rn).map(|b| b + imm as u64);
                if (rd as usize) < val.len() {
                    val[rd as usize] = v;
                }
            }
            Insn::St { size: 3, rt, rn, addr: Addr::Imm { off, mode: Mode::Offset } } => put(rn, off, get(&val, rt), &mut out, &mut stored),
            Insn::Stp { sz: 3, rt, rt2, rn, off, mode: Mode::Offset } => {
                put(rn, off, get(&val, rt), &mut out, &mut stored);
                put(rn, off + 8, get(&val, rt2), &mut out, &mut stored);
            }
            Insn::Bl { .. } | Insn::Blr { .. } => {
                val = [None; 33];
                stored.clear();
            }
            _ => {
                let mut w = vec![];
                crate::cfg::writes(ins, &mut w);
                for r in w {
                    if (r as usize) < val.len() {
                        val[r as usize] = None;
                    }
                    stored.retain(|s| s.0 != r);
                }
            }
        }
    }
    out
}

/// needs_typed for a block's signature: a pointer to a struct is a plain word, so `^{...}` does not count, nor does
/// a class name (`@"NSData"`, whose D is no long double).
pub fn block_needs_typed(enc: &str) -> bool {
    let b = enc.as_bytes();
    let (mut s, mut i) = (String::new(), 0);
    while i < b.len() {
        if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if b[i] == b'^' && i + 1 < b.len() && (b[i + 1] == b'{' || b[i + 1] == b'(') {
            let mut d = 0;
            i += 1;
            while i < b.len() {
                match b[i] {
                    b'{' | b'(' => d += 1,
                    b'}' | b')' => d -= 1,
                    _ => {}
                }
                i += 1;
                if d == 0 {
                    break;
                }
            }
            s.push_str("^v");
            continue;
        }
        s.push(b[i] as char);
        i += 1;
    }
    needs_typed(&s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macho::{Fixup, Import};

    const CODE: u64 = 0x1_0000_0100;
    const NOP: u32 = 0xd503_201f;
    const RET: u32 = 0xd65f_03c0;

    fn put(m: &mut Macho, a: u64, b: &[u8]) {
        let o = m.off_of(a).unwrap();
        m.data[o..o + b.len()].copy_from_slice(b);
    }
    fn put64(m: &mut Macho, a: u64, v: u64) {
        put(m, a, &v.to_le_bytes());
    }

    /// A function that fills a stack block (invoke at CODE+0x20, descriptor 0x100004100 made with adrp+add, stored
    /// with one stp at the literal's offsets 16 and 24), a global block in data (invoke CODE+0x28), and their
    /// descriptors: the first without, the second with copy/dispose helpers.
    fn blocks_image() -> (Macho, BTreeMap<u64, String>) {
        let code = [
            0x1000_0108, // adr x8, CODE+0x20
            0x9000_0029, // adrp x9, 0x100004000
            0x9104_0129, // add x9, x9, #0x100
            0xa901_27e8, // stp x8, x9, [sp, #16]
            RET,
            NOP,
            NOP,
            NOP,
            RET, // CODE+0x20: the stack block's invoke
            NOP,
            RET, // CODE+0x28: the global block's invoke
        ];
        let mut m = crate::cfg::tests::image(&code);
        m.func_starts.extend([CODE + 0x20, CODE + 0x28]);
        let rect = b"B40@?0{CGRect={CGPoint=dd}{CGSize=dd}}8\0";
        let plain = b"v24@?0@\"NSData\"8^{__CFError=}16\0";
        // stack block descriptor: reserved, size, signature
        put64(&mut m, 0x1_0000_4100, 0);
        put64(&mut m, 0x1_0000_4108, 40);
        put64(&mut m, 0x1_0000_4110, 0x1_0000_4200);
        put(&mut m, 0x1_0000_4200, rect);
        // global block: isa (bound), flags (global, has signature), reserved, invoke, descriptor with copy/dispose
        m.imports.push(Import { name: "__NSConcreteGlobalBlock".into(), lib_ordinal: 1, weak: false });
        let gi = m.imports.len() - 1;
        m.fixups.insert(0x1_0000_4300, Fixup::Bind { import: gi, addend: 0 });
        put(&mut m, 0x1_0000_4308, &0x5000_0000u32.to_le_bytes());
        put64(&mut m, 0x1_0000_4310, CODE + 0x28);
        put64(&mut m, 0x1_0000_4318, 0x1_0000_4140);
        put64(&mut m, 0x1_0000_4140, 0);
        put64(&mut m, 0x1_0000_4148, 32);
        put64(&mut m, 0x1_0000_4150, CODE + 0x24); // copy helper
        put64(&mut m, 0x1_0000_4158, CODE + 0x24); // dispose helper
        put64(&mut m, 0x1_0000_4160, 0x1_0000_4280);
        put(&mut m, 0x1_0000_4280, plain);
        let p = crate::cfg::Program::build(&m);
        let b = block_types(&m, &|a| p.entry_of.contains_key(&a), &mut p.insns.iter().map(|(a, (_, i))| (*a, i)));
        (m, b)
    }

    #[test]
    fn stack_and_global_block_invokes_get_their_signatures() {
        let (_, b) = blocks_image();
        assert_eq!(b.get(&(CODE + 0x20)).map(String::as_str), Some("B40@?0{CGRect={CGPoint=dd}{CGSize=dd}}8"));
        assert_eq!(b.get(&(CODE + 0x28)).map(String::as_str), Some("v24@?0@\"NSData\"8^{__CFError=}16"));
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn only_blocks_with_struct_values_are_typed() {
        // an NSRect by value: memory on x86_64, d0..d3 on arm64
        assert!(block_needs_typed("B40@?0{CGRect={CGPoint=dd}{CGSize=dd}}8"));
        assert!(block_needs_typed("v40@?0@\"NSDictionary\"8{_NSRange=QQ}16^B32"));
        // pointers to structs and class names (with a D in them) are plain words
        assert!(!block_needs_typed("v24@?0@\"NSData\"8^{__CFError=}16"));
        assert!(!block_needs_typed("v16@?0@\"STMediaStatusDomainData\"8"));
        assert!(!block_needs_typed("v44@?0@\"NSDictionary\"8Q16@\"NSString\"24B32Q36"));
    }
}
