use anathema_xboot::boot_data::{
    align_up, build_fake_system_table, crc32, efi_memory_map_len, finalize_boot_args_mmap, init_boot_args, pages,
    prepare_efi_memory_map, ring_text, set_boot_args_video, tsc_ratio_from_delta, bus_for_lapic, write_amfi_standin, AmfiSyms,
    write_amfi_validation_category, platform_mark, PlatformMark, CS_VALIDATION_CATEGORY_NONE, CS_VALIDATION_CATEGORY_PLATFORM,
    write_identity_tables_and_gdt, write_runtime_stub, write_amfi_team_id_rule, TeamIdSyms, AMFI_TEAMID_RT_OFF,
    AMFI_TEAMID_ROOM,
};
use anathema_xboot::macho::{rd32, rd64, KBASE};

#[test]
fn aligns_pages_computes_crc32_and_clamps_tsc_ratio() {
    assert_eq!(align_up(0, 4096), 0);
    assert_eq!(align_up(1, 4096), 4096);
    assert_eq!(align_up(4096, 4096), 4096);
    assert_eq!(align_up(4097, 4096), 8192);
    assert_eq!(pages(0), 0);
    assert_eq!(pages(1), 1);
    assert_eq!(pages(4096), 1);
    assert_eq!(pages(4097), 2);

    // IEEE 802.3 CRC-32 test vector
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);

    assert_eq!(tsc_ratio_from_delta(0), 8);
    assert_eq!(tsc_ratio_from_delta(240_000_000), 24);
    assert_eq!(tsc_ratio_from_delta(246_000_000), 25);
    assert_eq!(tsc_ratio_from_delta(10_000_000_000), 80);

    // krackan: 1996 MHz tsc, 24 MHz apic timer
    assert_eq!(bus_for_lapic(1_996_251_000, 24_000_000), (24_051_216, 83));
    // qemu/kvm: apic timer at 1 GHz, faster than half the tsc
    assert_eq!(bus_for_lapic(1_996_251_000, 1_000_000_000), (998_125_500, 2));
    assert_eq!(bus_for_lapic(500_000_000, 1_000_000_000), (500_000_000, 1));
}

#[test]
fn builds_runtime_stub_amfi_standin_and_fake_system_table() {
    let rt_va = KBASE + 0x208_0000;
    let mut rt_page = vec![0xffu8; 0x1000];
    write_runtime_stub(&mut rt_page, rt_va);
    assert_eq!(rd64(&rt_page, 0), 0x5652_4553_544e_5552); // "RUNTSERV"
    assert_eq!(rd32(&rt_page, 8), 0x0002_0000);
    let table_len = rd32(&rt_page, 12) as usize;
    assert_eq!(table_len, 24 + 14 * 8);
    let stored_crc = rd32(&rt_page, 16);
    let mut check_copy = rt_page[..table_len].to_vec();
    check_copy[16..20].fill(0);
    assert_eq!(crc32(&check_copy), stored_crc);
    for i in 0..14 {
        assert_eq!(rd64(&rt_page, 24 + i * 8), rt_va + 0x100);
    }
    assert_eq!(
        &rt_page[0x100..0x10b],
        &[0x48, 0xb8, 0x0e, 0, 0, 0, 0, 0, 0, 0x80, 0xc3]
    );

    let amfi_va = KBASE + 0x208_1000;
    let mut amfi_page = vec![0xffu8; 0x1000];
    write_amfi_standin(&mut amfi_page, amfi_va, None);
    for i in 0..256 {
        assert_eq!(rd64(&amfi_page, i * 8), amfi_va + 0x800);
    }
    assert_eq!(&amfi_page[0x800..0x803], &[0x31, 0xc0, 0xc3]);

    // Fake EFI system table
    let mut src_st = vec![0u8; 120];
    src_st[0..8].copy_from_slice(&0x5453_5953_2049_4249u64.to_le_bytes()); // "IBI SYST"
    src_st[12..16].copy_from_slice(&120u32.to_le_bytes());
    let mut cfg = vec![0u8; 48];
    cfg[0] = 0xaa;
    cfg[24] = 0xbb;
    let fake_st = build_fake_system_table(&src_st, &cfg, 0x150_0000, rt_va);
    assert_eq!(fake_st.len(), 0x2000);
    assert_eq!(rd64(&fake_st, 88), rt_va);
    assert_eq!(rd64(&fake_st, 104), 2);
    assert_eq!(rd64(&fake_st, 112), 0x150_0800);
    assert_eq!(fake_st[0x800], 0xaa);
    assert_eq!(fake_st[0x818], 0xbb);
    let st_crc = rd32(&fake_st, 16);
    let mut st_hdr = fake_st[..120].to_vec();
    st_hdr[16..20].fill(0);
    assert_eq!(crc32(&st_hdr), st_crc);
}

#[test]
fn stages_boot_args_video_and_memory_map() {
    let long_args = "a".repeat(1500);
    let mut ba = init_boot_args(
        &long_args,
        0x140_0000,
        0x900,
        0x10_0000,
        0x200_0000,
        KBASE + 0x142_0000,
        0x142_1000,
    );
    assert_eq!(ba.len(), 4096);
    assert_eq!(u16::from_le_bytes([ba[0], ba[1]]), 1);
    assert_eq!(u16::from_le_bytes([ba[2], ba[3]]), 2);
    assert_eq!(ba[4], 64);
    assert_eq!(u16::from_le_bytes([ba[6], ba[7]]), 0x40);
    assert!(ba[8..8 + 1023].iter().all(|&b| b == b'a'));
    assert_eq!(ba[8 + 1023], 0);
    assert_eq!(rd32(&ba, 1072), 0x140_0000);
    assert_eq!(rd32(&ba, 1076), 0x900);
    assert_eq!(rd32(&ba, 1080), 0x10_0000);
    assert_eq!(rd32(&ba, 1084), 0x200_0000);
    assert_eq!(rd32(&ba, 1104), 0x142_1000);
    assert_eq!(rd64(&ba, 1152), 100_000_000);
    assert_eq!(rd64(&ba, 1256), KBASE + 0x142_0000);

    // zero framebuffer rejected
    assert!(!set_boot_args_video(&mut ba, 0, 1024, 1024, 768, true));
    // above 4G: only the 64-bit Video, VideoV1 stays empty
    let mut hi = ba.clone();
    assert!(set_boot_args_video(&mut hi, 0xc_7000_0000, 1024, 1024, 768, true));
    assert_eq!(rd32(&hi, 1048), 0);
    assert_eq!(rd32(&hi, 1192), 2);
    assert_eq!(rd32(&hi, 1196), 1024 * 4);
    assert_eq!(rd32(&hi, 1200), 1024);
    assert_eq!(rd32(&hi, 1204), 768);
    assert_eq!(rd32(&hi, 1208), 32);
    assert_eq!(rd64(&hi, 1240), 0xc_7000_0000);
    assert_eq!(rd64(&hi, 1256), KBASE + 0x142_0000);
    assert!(set_boot_args_video(
        &mut ba,
        0xe000_0000,
        1920,
        1920,
        1080,
        true
    ));
    assert_eq!(rd32(&ba, 1048), 0xe000_0000);
    assert_eq!(rd32(&ba, 1052), 2);
    assert_eq!(rd32(&ba, 1056), 1920 * 4);
    assert_eq!(rd32(&ba, 1060), 1920);
    assert_eq!(rd32(&ba, 1064), 1080);
    assert_eq!(rd32(&ba, 1068), 32);
    assert_eq!(rd64(&ba, 1240), 0xe000_0000);

    // UEFI memory map sorting and EFI_MEMORY_RUNTIME stripping
    let desc_size = 48usize;
    let mut mmap = vec![0u8; 3 * desc_size];
    let entries = [
        (0x30_0000u64, (1u64 << 63) | 0x0f),
        (0x10_0000u64, 0x0f),
        (0x20_0000u64, (1u64 << 63) | 0x08),
    ];
    for (idx, (phys, attr)) in entries.iter().enumerate() {
        let base = idx * desc_size;
        mmap[base..base + 4].copy_from_slice(&7u32.to_le_bytes());
        mmap[base + 8..base + 16].copy_from_slice(&phys.to_le_bytes());
        mmap[base + 32..base + 40].copy_from_slice(&attr.to_le_bytes());
    }
    prepare_efi_memory_map(&mut mmap, desc_size);
    assert_eq!(rd64(&mmap, 8), 0x10_0000);
    assert_eq!(rd64(&mmap, desc_size + 8), 0x20_0000);
    assert_eq!(rd64(&mmap, 2 * desc_size + 8), 0x30_0000);
    assert_eq!(rd64(&mmap, 32), 0x0f);
    assert_eq!(rd64(&mmap, desc_size + 32), 0x08);
    assert_eq!(rd64(&mmap, 2 * desc_size + 32), 0x0f);

    finalize_boot_args_mmap(&mut ba, 0x141_0000, mmap.len() as u32, desc_size as u32, 1, 0x8000_0000);
    assert_eq!(rd32(&ba, 1032), 0x141_0000);
    assert_eq!(rd32(&ba, 1036), mmap.len() as u32);
    assert_eq!(rd32(&ba, 1040), desc_size as u32);
    assert_eq!(rd32(&ba, 1044), 1);
    assert_eq!(rd64(&ba, 1144), 0x8000_0000);
}

#[test]
fn builds_4gb_identity_page_tables_and_gdt() {
    let tables_pa = 0x500_0000u64;
    let mut buf = vec![0xffu8; 7 * 4096];
    write_identity_tables_and_gdt(&mut buf, tables_pa);

    assert_eq!(rd64(&buf, 0), (tables_pa + 4096) | 3);
    assert_eq!(rd64(&buf, 8), 0);
    for g in 0..4u64 {
        assert_eq!(
            rd64(&buf, 4096 + g as usize * 8),
            (tables_pa + 8192 + g * 4096) | 3
        );
    }
    // First and last 2 MiB identity page entries
    assert_eq!(rd64(&buf, 8192), 0x83);
    assert_eq!(
        rd64(&buf, 8192 + 3 * 4096 + 511 * 8),
        (3 * 0x4000_0000 + 511 * 0x20_0000) | 0x83
    );

    let gdt_off = 6 * 4096;
    assert_eq!(rd64(&buf, gdt_off), 0);
    assert_eq!(rd64(&buf, gdt_off + 8), 0x00cf_9a00_0000_ffff);
    assert_eq!(rd64(&buf, gdt_off + 16), 0x00cf_9200_0000_ffff);
    let gdtr_off = gdt_off + 0x40;
    assert_eq!(u16::from_le_bytes([buf[gdtr_off], buf[gdtr_off + 1]]), 23);
    assert_eq!(rd64(&buf, gdtr_off + 2), tables_pa + gdt_off as u64);
}

#[test]
fn drops_only_the_serial_boot_arg() {
    use anathema_xboot::boot_data::{without_serial_arg, DEFAULT_ARGS};
    assert_eq!(without_serial_arg(DEFAULT_ARGS), "-v debug=0x14e kt_fixed_zones=200 kt_var_heaps=6");
    assert_eq!(without_serial_arg("serial=3"), "");
    assert_eq!(without_serial_arg("-v  rd=md0"), "-v rd=md0");
}

#[test]
fn gives_the_kernel_its_vm_lock_timeout_only_under_a_hypervisor() {
    use anathema_xboot::boot_data::{with_vm_lock_timeout, VM_LOCK_TIMEOUT_US};
    // 0.5 s << 6, what ml_init_lock_timeout gives itself when it sees the hypervisor bit
    assert_eq!(VM_LOCK_TIMEOUT_US, 32_000_000);
    assert_eq!(with_vm_lock_timeout("-v serial=3", true), "-v serial=3 slto_us=32000000");
    assert_eq!(with_vm_lock_timeout("", true), "slto_us=32000000");
    // real hardware: unchanged
    assert_eq!(with_vm_lock_timeout("-v serial=3", false), "-v serial=3");
    // a timeout already on the command line wins
    assert_eq!(with_vm_lock_timeout("-v slto_us=1000", true), "-v slto_us=1000");
    assert_eq!(with_vm_lock_timeout("-v tlbto_us=50000", true), "-v tlbto_us=50000 slto_us=32000000");
}

#[test]
fn reads_the_kernel_log_ring_in_write_order() {
    // not wrapped: text then zeros
    assert_eq!(ring_text(b"abc\0\0\0", 3), b"abc");
    // wrapped: oldest part starts at bufx
    assert_eq!(ring_text(b"lo wor\0hel", 7), b"hello wor");
    // bufx past the end is clamped
    assert_eq!(ring_text(b"ab", 9), b"ab");
}

#[test]
fn hands_the_kernel_only_the_filled_part_of_the_memory_map_buffer() {
    let desc_size = 48usize;
    // exit_boot_services returns map_size bytes of descriptors plus room for 8 more that nothing initialised
    assert_eq!(efi_memory_map_len(60 * desc_size, 52 * desc_size, 0x10000), 52 * desc_size);
    // a buffer with no slack, and a map_size that claims more than the buffer holds
    assert_eq!(efi_memory_map_len(52 * desc_size, 52 * desc_size, 0x10000), 52 * desc_size);
    assert_eq!(efi_memory_map_len(10 * desc_size, 52 * desc_size, 0x10000), 10 * desc_size);
    // the loader's 64 KB copy area is a hard cap
    assert_eq!(efi_memory_map_len(0x20000, 0x18000, 0x10000), 0x10000);

    // stale tail bytes must not survive: the length stops before them, so sorting and the kernel never see them
    let mut buf = vec![0xa5u8; 3 * desc_size];
    for (i, phys) in [0x20_0000u64, 0x10_0000].iter().enumerate() {
        let o = i * desc_size;
        buf[o..o + desc_size].fill(0);
        buf[o..o + 4].copy_from_slice(&7u32.to_le_bytes());
        buf[o + 8..o + 16].copy_from_slice(&phys.to_le_bytes());
        buf[o + 24..o + 32].copy_from_slice(&1u64.to_le_bytes());
    }
    let len = efi_memory_map_len(buf.len(), 2 * desc_size, 0x10000);
    prepare_efi_memory_map(&mut buf[..len], desc_size);
    assert_eq!(rd64(&buf, 8), 0x10_0000);
    assert_eq!(rd64(&buf, desc_size + 8), 0x20_0000);
    assert!(buf[2 * desc_size..].iter().all(|&b| b == 0xa5));
}

/// Runs the entitlement queries (tools/amfi_entitlement.c) against a made-up kernel: the addresses the loader fills in
/// are the functions below.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
mod entitlements {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::SeqCst};

    static ALLOCATED: AtomicI64 = AtomicI64::new(0);
    static RETAINED: AtomicI64 = AtomicI64::new(0);
    static PARSED: AtomicUsize = AtomicUsize::new(0);
    static METACLASS: u8 = 0;

    extern "sysv64" fn kalloc(size: u64, _flags: u32) -> *mut u8 {
        ALLOCATED.fetch_add(size as i64, SeqCst);
        Box::leak(vec![0xaau8; size as usize].into_boxed_slice()).as_mut_ptr()
    }
    extern "sysv64" fn kfree(p: *mut u8, size: u64) {
        ALLOCATED.fetch_sub(size as i64, SeqCst);
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, size as usize)) });
    }
    /// the test's "vnode" is the cs_blob; asks for any slice at the process's offset
    extern "sysv64" fn cs_blob_get(vnode: *mut c_void, cpu: i32, sub: i32, off: i64) -> *mut c_void {
        assert_eq!((cpu, sub, off), (-1, -1, 0x4000));
        vnode
    }
    #[repr(C)]
    struct Object(*const [extern "sysv64" fn(*const c_void); 6]);
    unsafe impl Sync for Object {}
    extern "sysv64" fn retain(_: *const c_void) {
        RETAINED.fetch_add(1, SeqCst);
    }
    extern "sysv64" fn release(_: *const c_void) {
        RETAINED.fetch_sub(1, SeqCst);
    }
    extern "sysv64" fn other(_: *const c_void) {
        panic!("only retain and release are called");
    }
    static VTABLE: [extern "sysv64" fn(*const c_void); 6] = [other, other, other, other, retain, release];
    static DICT: Object = Object(&VTABLE);
    static VALUE: Object = Object(&VTABLE);
    extern "sysv64" fn unserialize(xml: *const c_char, size: u64, err: *mut *mut c_void) -> *const Object {
        assert!(err.is_null());
        let s = unsafe { CStr::from_ptr(xml) };
        assert_eq!(s.to_bytes_with_nul().len() as u64, size);
        assert!(s.to_str().unwrap().ends_with("</plist>"));
        PARSED.fetch_add(1, SeqCst);
        RETAINED.fetch_add(1, SeqCst);
        &DICT
    }
    extern "sysv64" fn cast(o: *const c_void, m: *const c_void) -> *const c_void {
        assert_eq!(m, &METACLASS as *const u8 as *const c_void);
        o
    }
    extern "sysv64" fn get_object(_: *const c_void, _key: *const c_char) -> *const Object {
        &VALUE
    }
    /// the test marks a platform process with byte 0x10 of its proc
    extern "sysv64" fn platform(p: *const u8) -> i32 {
        unsafe { *p.add(0x10) as i32 }
    }

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
	<!-- <key>commented</key><true/> -->
	<key>yes</key>
	<true/>
	<key>no</key><false/>
	<key>text</key><string>one</string>
	<key>list</key><array><string>one</string><string>two</string></array>
	<key>empty</key><dict/>
	<key>nested</key><dict><key>inner</key><true/></dict>
	<key>number</key><integer>1</integer>
	<key>com.apple.private.responsibility.set-to-other</key><true/>
	<key>com.apple.private.responsibility.set-to-self</key><string>one</string>
	<key>com.apple.keystore.lockunlock</key><true/>
	<key>com.apple.applekeystore.selector.keybag_load</key><true/>
	<key>com.apple.keystoreish</key><true/>
	<key>last</key><true/>
</dict></plist>"#;

    #[repr(align(16))]
    struct Proc([u8; 0x600]);
    /// a process whose file has these entitlements: (proc, what it points to)
    fn process(xml: Option<&str>) -> (Box<Proc>, Vec<Vec<u8>>) {
        let mut keep = vec![];
        let mut csb = vec![0u8; 0x100];
        if let Some(x) = xml {
            let mut b = 0xfade_7171u32.to_be_bytes().to_vec();
            b.extend(((x.len() + 8) as u32).to_be_bytes());
            b.extend(x.as_bytes());
            csb[0xc0..0xc8].copy_from_slice(&(b.as_ptr() as u64).to_le_bytes());
            keep.push(b);
        }
        let mut p = Box::new(Proc([0; 0x600]));
        p.0[0x5d8..0x5e0].copy_from_slice(&(csb.as_ptr() as u64).to_le_bytes());
        p.0[0x5e0..0x5e8].copy_from_slice(&0x4000u64.to_le_bytes());
        keep.push(csb);
        (p, keep)
    }

    #[test]
    fn answers_come_from_what_the_program_declares() {
        extern "C" {
            fn mmap(a: *mut c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut c_void;
        }
        let syms = AmfiSyms {
            kalloc_data: kalloc as *const () as u64,
            kfree_data: kfree as *const () as u64,
            ubc_cs_blob_get: cs_blob_get as *const () as u64,
            os_unserialize_xml: unserialize as *const () as u64,
            safe_meta_cast: cast as *const () as u64,
            osdict_metaclass: &METACLASS as *const u8 as u64,
            osdict_get_object: get_object as *const () as u64,
            csproc_get_platform_binary: platform as *const () as u64,
        };
        let page = unsafe {
            let m = mmap(std::ptr::null_mut(), 0x1000, 7, 0x22, -1, 0); // rwx, private, anonymous
            assert!(m as isize != -1);
            std::slice::from_raw_parts_mut(m as *mut u8, 0x1000)
        };
        let va = page.as_ptr() as u64;
        write_amfi_standin(page, va, Some(&syms));
        let slot = |o: usize| rd64(page, o);
        let held: extern "sysv64" fn(*const Proc, *const c_char) -> i32 = unsafe { std::mem::transmute(slot(0x1c8)) };
        let string: extern "sysv64" fn(*const Proc, *const c_char, *const c_char) -> i32 = unsafe { std::mem::transmute(slot(0x1d8)) };
        let object: extern "sysv64" fn(*const Proc, *const c_char, *mut *const Object) -> i32 = unsafe { std::mem::transmute(slot(0x1e8)) };
        let c = |s: &str| CString::new(s).unwrap();

        let (p, _keep) = process(Some(XML));
        let ask = |k: &str| held(&*p, c(k).as_ptr()) == 0;
        assert!(ask("yes") && ask("last"));
        for k in ["no", "text", "list", "nested", "inner", "commented", "number", "empty", "ye", "yess", "", "absent"] {
            assert!(!ask(k), "{k}");
        }
        assert_eq!(held(&*p, std::ptr::null()), 1);

        let has = |k: &str, v: &str| string(&*p, c(k).as_ptr(), c(v).as_ptr()) == 0;
        assert!(has("text", "one") && has("list", "one") && has("list", "two"));
        assert!(!has("text", "on") && !has("text", "ones") && !has("list", "three") && !has("yes", "true") && !has("absent", "one"));

        let mut out = std::ptr::null();
        for (k, rc) in [("text", 0), ("number", 0), ("no", 0), ("absent", 1), ("inner", 1)] {
            assert_eq!(object(&*p, c(k).as_ptr(), &mut out), rc, "{k}");
            assert_eq!(out, if rc == 0 { &VALUE as *const Object } else { std::ptr::null() });
        }
        // one reference per returned value for the caller, the dictionaries and buffers are gone, and keys the
        // program lacks never reach the parser
        assert_eq!((RETAINED.load(SeqCst), ALLOCATED.load(SeqCst), PARSED.load(SeqCst)), (3, 0, 3));

        // the responsibility keys: declared is not enough, the process must be platform code (our trust cache list)
        let other = "com.apple.private.responsibility.set-to-other";
        let to_self = "com.apple.private.responsibility.set-to-self";
        assert!(!ask(other) && !has(to_self, "one"));
        assert_eq!(object(&*p, c(other).as_ptr(), &mut out), 1);
        let (mut plat, _keep3) = process(Some(XML));
        plat.0[0x10] = 1;
        assert!(held(&*plat, c(other).as_ptr()) == 0 && held(&*plat, c("yes").as_ptr()) == 0);
        assert_eq!(string(&*plat, c(to_self).as_ptr(), c("one").as_ptr()), 0);
        assert_eq!(object(&*plat, c(other).as_ptr(), &mut out), 0);
        RETAINED.fetch_sub(1, SeqCst);
        assert_eq!(held(&*plat, c("com.apple.private.responsibility.set-arbitrary").as_ptr()), 1);
        assert_eq!(held(std::ptr::null(), c(other).as_ptr()), 1);
        // the key bag keys (AppleKeyStore's gates) likewise: an ad hoc program that declares them is not let in
        for k in ["com.apple.keystore.lockunlock", "com.apple.applekeystore.selector.keybag_load"] {
            assert_eq!((held(&*p, c(k).as_ptr()), held(&*plat, c(k).as_ptr())), (1, 0), "{k}");
            assert_eq!(object(&*p, c(k).as_ptr(), &mut out), 1, "{k}");
        }
        assert_eq!(held(&*p, c("com.apple.keystoreish").as_ptr()), 0, "only the key bag families");

        // the other gated families (`gated` in amfi_entitlement.c), one block each: (key, gated). A gated key the
        // ad-hoc program declares is not held, the same key from platform code is; a neighbour that is not in the
        // family stays as declared.
        let families: &[(&str, bool)] = &[
            // task ports
            ("task_for_pid-allow", true),
            ("com.apple.system-task-ports", true),
            ("com.apple.system-task-ports.name.safe", true),
            ("com.apple.system-task-ports.control", true),
            ("com.apple.security.get-task-allow", false),
            ("task_for_pid", false),
            // amfi
            ("com.apple.private.amfi.can-load-cdhash", true),
            ("com.apple.private.amfi.can-execute-cdhash", true),
            ("com.apple.private.amfi.can-allow-task-for-pid", true),
            ("com.apple.private.amfiX", false),
            // rootless
            ("com.apple.rootless.install", true),
            ("com.apple.rootless.install.heritable", true),
            ("com.apple.rootless.storage.TCC", true),
            ("com.apple.rootlessX", false),
            // security
            ("com.apple.private.security.container-manager", true),
            ("com.apple.private.security.storage.AppDataContainers", true),
            ("com.apple.private.security.disk-device-access", true),
            ("com.apple.security.app-sandbox", false),
        ];
        let decl: String = families.iter().map(|(k, _)| format!("<key>{k}</key><true/>")).collect();
        let fxml = XML.replace("\t<key>last</key>", &format!("\t{decl}\n\t<key>last</key>"));
        let (fp, _kf) = process(Some(&fxml));
        let (mut fplat, _kfp) = process(Some(&fxml));
        fplat.0[0x10] = 1;
        for &(k, gated) in families {
            assert_eq!(held(&*fp, c(k).as_ptr()), gated as i32, "{k}");
            assert_eq!(held(&*fplat, c(k).as_ptr()), 0, "{k}");
        }
        assert!(held(&*fp, c("yes").as_ptr()) == 0 && held(&*fp, c("last").as_ptr()) == 0);

        // no entitlements in the signature; no signature; no file (the kernel)
        let (plain, _keep2) = process(None);
        assert_eq!(held(&*plain, c("yes").as_ptr()), 1);
        assert_eq!(object(&*plain, c("yes").as_ptr(), &mut out), 1);
        let none = Box::new(Proc([0; 0x600]));
        assert_eq!(held(&*none, c("yes").as_ptr()), 1);
        assert_eq!(held(std::ptr::null(), c("yes").as_ptr()), 1);
        // cut off in the middle of a tag, as a damaged blob may be
        for n in 1..XML.len() {
            let (cut, _k) = process(Some(&XML[..n]));
            held(&*cut, c("absent").as_ptr());
            string(&*cut, c("list").as_ptr(), c("three").as_ptr());
        }

        // the validation category setter
        let set: extern "sysv64" fn(u64, *mut u8) -> i32 = unsafe { std::mem::transmute(slot(0x1a8)) };
        let mut blob = [0u8; 0x100];
        assert_eq!((set(0, blob.as_mut_ptr()), rd32(&blob, 0xe0)), (0, 1));
        assert_eq!(slot(0x1f0), va + 0x800);
    }

    /// the test marks a platform blob with byte 0x20 of its cs_blob, as CS_PLATFORM_BINARY would be
    extern "sysv64" fn blob_platform(b: *const u8) -> i32 {
        unsafe { (*b.add(0x20) != 0) as i32 }
    }

    /// The validation category the stand-in stamps on a blob at `_ubc_cs_blob_add` (slot 0x1a8), which csops
    /// CS_OPS_VALIDATION_CATEGORY reports: with the platform mark on only platform code gets PLATFORM, ad-hoc code
    /// gets NONE; with the mark off the loader keeps the old setter and every blob gets PLATFORM.
    #[test]
    fn validation_category_is_platform_only_for_platform_code() {
        extern "C" {
            fn mmap(a: *mut c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut c_void;
        }
        let syms = AmfiSyms {
            kalloc_data: kalloc as *const () as u64,
            kfree_data: kfree as *const () as u64,
            ubc_cs_blob_get: cs_blob_get as *const () as u64,
            os_unserialize_xml: unserialize as *const () as u64,
            safe_meta_cast: cast as *const () as u64,
            osdict_metaclass: &METACLASS as *const u8 as u64,
            osdict_get_object: get_object as *const () as u64,
            csproc_get_platform_binary: platform as *const () as u64,
        };
        let page = unsafe {
            let m = mmap(std::ptr::null_mut(), 0x1000, 7, 0x22, -1, 0); // rwx, private, anonymous
            assert!(m as isize != -1);
            std::slice::from_raw_parts_mut(m as *mut u8, 0x1000)
        };
        let va = page.as_ptr() as u64;
        // stamps one fresh (INVALID) blob, returns (rc, category)
        let stamp = |page: &[u8], platform: bool| {
            let set: extern "sysv64" fn(u64, *mut u8) -> i32 = unsafe { std::mem::transmute(rd64(page, 0x1a8)) };
            let mut blob = [0u8; 0x100];
            blob[0x20] = platform as u8;
            let rc = set(0, blob.as_mut_ptr());
            assert_eq!(blob.iter().enumerate().filter(|&(i, &b)| b != 0 && !(0xe0..0xe4).contains(&i) && i != 0x20).count(), 0);
            (rc, rd32(&blob, 0xe0))
        };

        // mark off: what the loader writes is unchanged, PLATFORM for everyone
        write_amfi_standin(page, va, Some(&syms));
        assert_eq!(stamp(page, true), (0, 1));
        assert_eq!(stamp(page, false), (0, 1));

        // mark on: platform code PLATFORM, ad-hoc code NONE
        write_amfi_validation_category(page, va, blob_platform as *const () as u64);
        assert_eq!(stamp(page, true), (0, CS_VALIDATION_CATEGORY_PLATFORM));
        assert_eq!(stamp(page, false), (0, CS_VALIDATION_CATEGORY_NONE));
        let set: extern "sysv64" fn(u64, *mut u8) -> i32 = unsafe { std::mem::transmute(rd64(page, 0x1a8)) };
        assert_eq!(set(0, std::ptr::null_mut()), 0);
        // the entitlement queries after it are untouched, and no other slot moved
        assert_eq!(rd64(page, 0x1a8), va + 0x810);
        assert_eq!(&page[0x800..0x803], &[0x31, 0xc0, 0xc3]);
        let filled: Vec<usize> = (0..256).filter(|&i| rd64(page, i * 8) != va + 0x800).map(|i| i * 8).collect();
        assert_eq!(filled, [0x1a8, 0x1c8, 0x1d8, 0x1e8]);
        let held: extern "sysv64" fn(*const Proc, *const c_char) -> i32 = unsafe { std::mem::transmute(rd64(page, 0x1c8)) };
        let (p, _keep) = process(Some(XML));
        assert_eq!(held(&*p, CString::new("yes").unwrap().as_ptr()), 0);
    }
}

/// Runs the team id rule (tools/amfi_teamid.c) where the loader puts it, in front of the validation category setter, on
/// made-up blobs: the cs_blob is 0x100 bytes whose accessors below read the test's own fields, the signature is built
/// here, and `kernel_team_id` reads the team id the way _ubc_cs_blob_add does right after the slot returns.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
mod team_id {
    use super::*;
    use std::ffi::c_void;

    // the test's cs_blob: platform byte at 0x20 (as the validation category test), size 0x40, superblob 0x50, CD 0xa0;
    // the category setter writes 0xe0
    extern "sysv64" fn platform(b: *const u8) -> i32 {
        unsafe { (*b.add(0x20) != 0) as i32 }
    }
    extern "sysv64" fn size(b: *const u8) -> u64 {
        unsafe { (b.add(0x40) as *const u64).read_unaligned() }
    }
    extern "sysv64" fn addr(b: *const u8) -> u64 {
        unsafe { (b.add(0x50) as *const u64).read_unaligned() }
    }
    extern "sysv64" fn code_directory(b: *const u8) -> u64 {
        unsafe { (b.add(0xa0) as *const u64).read_unaligned() }
    }

    const TEAM: &str = "ANXTEST001";
    const CMS_SLOT: u32 = 0x10000;

    /// An embedded signature: one CodeDirectory (version 0x20400, team id `team`), then, if `cms` is given, the CMS
    /// slot with that many bytes of content (0: the empty wrapper of an ad-hoc signature). Returns it and the CD's
    /// offset.
    fn signature(team: Option<&str>, cms: Option<usize>, version: u32) -> (Vec<u8>, usize) {
        let be = |v: &mut Vec<u8>, o: usize, x: u32| v[o..o + 4].copy_from_slice(&x.to_be_bytes());
        let mut cd = vec![0u8; 0x58];
        be(&mut cd, 0, 0xfade0c02);
        be(&mut cd, 8, version);
        be(&mut cd, 0xc, 2); // CS_ADHOC, as the program says of itself
        be(&mut cd, 0x14, 0x58);
        cd.extend(b"com.anathema.csprobe\0");
        if let Some(t) = team {
            let at = cd.len() as u32;
            be(&mut cd, 0x30, at);
            cd.extend(t.as_bytes());
            cd.push(0);
        }
        let n = cd.len() as u32;
        be(&mut cd, 4, n);
        let count = 1 + cms.is_some() as usize;
        let mut sb = vec![0u8; 12 + 8 * count];
        be(&mut sb, 0, 0xfade0cc0);
        be(&mut sb, 8, count as u32);
        let cd_at = sb.len();
        be(&mut sb, 12 + 4, cd_at as u32);
        sb.extend(&cd);
        if let Some(c) = cms {
            let at = sb.len() as u32;
            be(&mut sb, 20, CMS_SLOT);
            be(&mut sb, 24, at);
            sb.extend(0xfade0b01u32.to_be_bytes());
            sb.extend(((8 + c) as u32).to_be_bytes());
            sb.extend(vec![0x30u8; c]);
        }
        let n = sb.len() as u32;
        be(&mut sb, 4, n);
        (sb, cd_at)
    }

    /// what the kernel keeps as the blob's team id after the slot (xnu-12377 csblob_parse_teamid; none for platform)
    fn kernel_team_id(cd: &[u8], platform: bool) -> Option<String> {
        let be = |o: usize| u32::from_be_bytes(cd[o..o + 4].try_into().unwrap()) as usize;
        if platform || cd.len() < 0x34 || be(8) < 0x20200 || be(0x30) == 0 {
            return None;
        }
        let s = &cd[be(0x30)..];
        Some(String::from_utf8(s[..s.iter().position(|&b| b == 0).unwrap()].to_vec()).unwrap())
    }

    fn rwx_page() -> &'static mut [u8] {
        extern "C" {
            fn mmap(a: *mut c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut c_void;
        }
        unsafe {
            let m = mmap(std::ptr::null_mut(), 0x1000, 7, 0x22, -1, 0); // rwx, private, anonymous
            assert!(m as isize != -1);
            std::slice::from_raw_parts_mut(m as *mut u8, 0x1000)
        }
    }

    /// Calls slot 0x1a8 of `page` on a blob of `sig` (`size` bytes of it readable, the CD at `cd_at`):
    /// (rc, the team id the kernel then keeps, validation category, the signature afterwards).
    fn attach(page: &[u8], sig: &[u8], cd_at: usize, size: usize, plat: bool) -> (i32, Option<String>, u32, Vec<u8>) {
        attach_with_category(page, sig, cd_at, size, plat, 0)
    }

    /// The same on a blob AnathemaAMFI's vnode_check_signature already gave category `cat` (devid.c: 6 Developer ID,
    /// 4 App Store), as _ubc_cs_blob_add's blob carries it when it calls the slot.
    fn attach_with_category(
        page: &[u8],
        sig: &[u8],
        cd_at: usize,
        size: usize,
        plat: bool,
        cat: u32,
    ) -> (i32, Option<String>, u32, Vec<u8>) {
        let slot: extern "sysv64" fn(u64, *mut u8) -> i32 = unsafe { std::mem::transmute(rd64(page, 0x1a8)) };
        let mut sig = sig.to_vec();
        let mut blob = [0u8; 0x100];
        blob[0x20] = plat as u8;
        blob[0xe0..0xe4].copy_from_slice(&cat.to_le_bytes());
        blob[0x40..0x48].copy_from_slice(&(size as u64).to_le_bytes());
        blob[0x50..0x58].copy_from_slice(&(sig.as_mut_ptr() as u64).to_le_bytes());
        blob[0xa0..0xa8].copy_from_slice(&(sig.as_mut_ptr() as u64 + cd_at as u64).to_le_bytes());
        let rc = slot(0, blob.as_mut_ptr());
        let team = kernel_team_id(&sig[cd_at..], plat);
        (rc, team, rd32(&blob, 0xe0), sig)
    }

    #[test]
    fn signatures_without_cms_keep_no_team_id_while_the_platform_mark_is_on() {
        let syms = AmfiSyms {
            kalloc_data: 0,
            kfree_data: 0,
            ubc_cs_blob_get: 0,
            os_unserialize_xml: 0,
            safe_meta_cast: 0,
            osdict_metaclass: 0,
            osdict_get_object: 0,
            csproc_get_platform_binary: 0,
        };
        let tsyms = TeamIdSyms {
            csblob_get_platform_binary: platform as *const () as u64,
            csblob_get_addr: addr as *const () as u64,
            csblob_get_size: size as *const () as u64,
            csblob_get_code_directory: code_directory as *const () as u64,
        };
        let page = rwx_page();
        let va = page.as_ptr() as u64;
        let rt = rwx_page();
        let code_va = rt.as_ptr() as u64 + AMFI_TEAMID_RT_OFF as u64;
        let team = Some(TEAM.to_string());
        let adhoc = signature(Some(TEAM), Some(0), 0x20400);
        let linker = signature(Some(TEAM), None, 0x20400);
        let cms = signature(Some(TEAM), Some(0x400), 0x20400);

        // mark off: the loader writes the stand-in alone, and an ad-hoc program keeps the team id it wrote
        write_amfi_standin(page, va, Some(&syms));
        assert_eq!(attach(page, &adhoc.0, adhoc.1, adhoc.0.len(), false), (0, team.clone(), 1, adhoc.0.clone()));

        // mark on: validation category, then the team id rule in front of it
        write_amfi_validation_category(page, va, platform as *const () as u64);
        write_amfi_team_id_rule(page, &mut rt[AMFI_TEAMID_RT_OFF..AMFI_TEAMID_RT_OFF + AMFI_TEAMID_ROOM], code_va, &tsyms);

        // ad hoc and linker-signed: no team id; only the CD's teamOffset changed, and the category is still stamped
        for (sig, cd_at) in [&adhoc, &linker] {
            let (rc, t, cat, after) = attach(page, sig, *cd_at, sig.len(), false);
            assert_eq!((rc, t, cat), (0, None, CS_VALIDATION_CATEGORY_NONE));
            let changed: Vec<usize> = (0..sig.len()).filter(|&i| sig[i] != after[i]).collect();
            assert_eq!(changed, [cd_at + 0x33], "only the low byte of teamOffset was nonzero");
        }
        // a CMS signature keeps its team id (not verified: the stand-in has no certificate check)
        assert_eq!(attach(page, &cms.0, cms.1, cms.0.len(), false), (0, team.clone(), 10, cms.0.clone()));
        // a CMS signature AnathemaAMFI verified keeps the category it gave and its team id (csops hands that out
        // because the kext also set CS_SIGNED); one it did not verify is NONE as above
        for cat in [4, 6] {
            assert_eq!(attach_with_category(page, &cms.0, cms.1, cms.0.len(), false, cat), (0, team.clone(), cat, cms.0.clone()));
        }
        // platform code: the kernel itself keeps none, and the rule does not touch the signature
        assert_eq!(attach(page, &adhoc.0, adhoc.1, adhoc.0.len(), true), (0, None, 1, adhoc.0.clone()));
        // no team id to begin with, or a CD too old to have one: nothing to change
        for sig in [signature(None, Some(0), 0x20400), signature(Some(TEAM), Some(0), 0x20100)] {
            let r = attach(page, &sig.0, sig.1, sig.0.len(), false);
            assert_eq!((r.0, r.1, r.3), (0, None, sig.0.clone()));
        }
        // what it cannot read it leaves alone: a superblob longer than the blob, a CD outside it, damaged magics
        for n in 0..adhoc.0.len() {
            assert_eq!(attach(page, &adhoc.0, adhoc.1, n, false).3, adhoc.0, "size {n}");
        }
        assert_eq!(attach(page, &adhoc.0, adhoc.0.len() - 8, adhoc.0.len(), false).3, adhoc.0);
        for at in [0, adhoc.1] {
            let mut bad = adhoc.0.clone();
            bad[at] ^= 1;
            assert_eq!(attach(page, &bad, adhoc.1, bad.len(), false).3, bad);
        }
        let slot: extern "sysv64" fn(u64, *mut u8) -> i32 = unsafe { std::mem::transmute(rd64(page, 0x1a8)) };
        assert_eq!(slot(0, std::ptr::null_mut()), 0);
        // only slot 0x1a8 moved; the code stays in its room
        assert_ne!(rd64(page, 0x1a8), va + 0x810);
        let filled: Vec<usize> = (0..256).filter(|&i| rd64(page, i * 8) != va + 0x800).map(|i| i * 8).collect();
        assert_eq!(filled, [0x1a8, 0x1c8, 0x1d8, 0x1e8]);
        assert!(rt[..AMFI_TEAMID_RT_OFF].iter().chain(&rt[AMFI_TEAMID_RT_OFF + AMFI_TEAMID_ROOM..]).all(|&b| b == 0));
    }
}

/// A kext collection with AnathemaAMFI's default-on marking text and a trust cache slot holding `count` entries.
fn kc_with_mark(text: bool, count: u32) -> Vec<u8> {
    let mut kc = vec![0u8; 64];
    if text {
        kc.extend(b"... marked platform binaries (anx_tc_platform=0 turns it off)\0");
    }
    kc.extend(b"AnathemaTCSlot1\0");
    kc.extend(16384u32.to_le_bytes());
    let len = if count == 0 { 0 } else { 64 + 22 * count };
    kc.extend(len.to_le_bytes());
    if count > 0 {
        let mut list = vec![0u8; len as usize];
        list[..4].copy_from_slice(b"ANTC");
        list[4..8].copy_from_slice(&1u32.to_le_bytes());
        list[24..28].copy_from_slice(&count.to_le_bytes());
        kc.extend(list);
    }
    kc.extend([0u8; 256]);
    kc
}

#[test]
fn validation_category_follows_the_trust_cache_platform_mark() {
    let args = "-v serial=3 debug=0x14e";
    assert_eq!(platform_mark(args, &kc_with_mark(true, 3)), PlatformMark::On);
    assert_eq!(platform_mark("-v anx_tc_platform=1", &kc_with_mark(true, 3)), PlatformMark::On);
    for off in ["anx_tc_platform=0", "anx_tc_platform=0x0", "anx_tc_platform=", "anx_tc_platform=no"] {
        assert_eq!(platform_mark(&format!("{args} {off}"), &kc_with_mark(true, 3)), PlatformMark::OffByArg, "{off}");
    }
    // main without the trust cache: no marking code, or a kext with an empty slot
    assert_eq!(platform_mark(args, &kc_with_mark(false, 3)), PlatformMark::OffNoMarkCode);
    assert_eq!(platform_mark(args, &[]), PlatformMark::OffNoMarkCode);
    assert_eq!(platform_mark(args, &kc_with_mark(true, 0)), PlatformMark::OffNoList);
    let mut two = kc_with_mark(true, 3);
    two.extend(kc_with_mark(false, 3));
    assert_eq!(platform_mark(args, &two), PlatformMark::OffNoList);
    assert!(PlatformMark::On.on() && !PlatformMark::OffNoList.on());
}

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
mod amfi_trace {
    use anathema_xboot::boot_data::{write_amfi_standin, write_amfi_trace, AMFI_TRACE_ENTS, AMFI_TRACE_ENTS_OFF, AMFI_TRACE_HDR_OFF, AMFI_TRACE_SIZE};
    use anathema_xboot::macho::{rd32, rd64};
    use std::ffi::c_void;

    extern "C" {
        fn mmap(a: *mut c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut c_void;
    }

    // eight arguments: six in registers, two on the stack, and rax as a varargs caller leaves it
    extern "sysv64" fn eight(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64, h: u64) -> u64 {
        a ^ b.rotate_left(8) ^ c.rotate_left(16) ^ d.rotate_left(24) ^ e.rotate_left(32) ^ f.rotate_left(40) ^ g.rotate_left(48) ^ h.rotate_left(56)
    }

    #[inline(never)]
    fn call8(f: u64, x: u64) -> u64 {
        let f: extern "sysv64" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> u64 = unsafe { std::mem::transmute(f) };
        f(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7)
    }

    /// The call log hands every call on unchanged (all argument registers and stack arguments, the stand-in's answer),
    /// and counts each (slot, caller) before and after AnathemaAMFI marks itself started. Without the thunks' argument
    /// saving the eight-argument answer differs; without `started` every call counts as "before".
    #[test]
    fn the_call_log_changes_no_answer_and_counts_before_and_after_the_kext() {
        let (page, region) = unsafe {
            let m = mmap(std::ptr::null_mut(), 0x1000 + AMFI_TRACE_SIZE, 7, 0x22, -1, 0); // rwx, private, anonymous
            assert!(m as isize != -1);
            let all = std::slice::from_raw_parts_mut(m as *mut u8, 0x1000 + AMFI_TRACE_SIZE);
            all.split_at_mut(0x1000)
        };
        let va = page.as_ptr() as u64;
        write_amfi_standin(page, va, None);
        page[0x40..0x48].copy_from_slice(&(eight as *const () as u64).to_le_bytes());
        let rva = region.as_ptr() as u64;
        let table = write_amfi_trace(region, rva, va);
        assert_eq!(table, rva);
        let (s8, s39) = (rd64(region, 8 * 8), rd64(region, 0x1c8));
        let slot = |i: usize| if i == 8 { s8 } else { assert_eq!(i, 0x39); s39 };

        let x = 0x1122_3344_5566_7788u64;
        assert_eq!(call8(slot(8), x), eight(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7));
        assert_eq!(call8(slot(8), 5), eight(5, 6, 7, 8, 9, 10, 11, 12));
        let zero: extern "sysv64" fn(u64) -> u64 = unsafe { std::mem::transmute(slot(0x1c8 / 8)) };
        assert_eq!(zero(7), 0);

        // the kext's start: started = 1
        let h = AMFI_TRACE_HDR_OFF;
        region[h + 36] = 1;
        assert_eq!(call8(slot(8), 9), eight(9, 10, 11, 12, 13, 14, 15, 16));

        let ents: Vec<(u64, u32, u32, u64)> = (0..AMFI_TRACE_ENTS)
            .map(|i| AMFI_TRACE_ENTS_OFF + i * 32)
            .filter(|&o| rd64(region, o) != 0)
            .map(|o| (rd64(region, o), rd32(region, o + 8), rd32(region, o + 12), rd64(region, o + 16)))
            .collect();
        let slots: Vec<(u64, u32, u32)> = ents.iter().map(|&(k, b, a, _)| ((k >> 48) & 0x7fff, b, a)).collect();
        assert_eq!(ents.len(), 2, "{ents:x?}");
        assert!(slots.contains(&(8, 2, 1)) && slots.contains(&(0x39, 1, 0)), "{slots:?}");
        // every caller's return address is inside call8 or this test, the first sequence numbers 0 and 2
        let mut seqs: Vec<u64> = ents.iter().map(|e| e.3).collect();
        seqs.sort();
        assert_eq!(seqs, [0, 2]);
        assert_eq!(rd64(region, h + 40), 4);
    }
}
