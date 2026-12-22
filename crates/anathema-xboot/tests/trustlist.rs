use anathema_media::trustcache::{encode, Entry, FLAG_M27AOT, HASH_SHA256};
use anathema_xboot::boot_data::{amfi_pairing, AMFI_TAKE_OVER_TEXT};
use anathema_xboot::trustlist::{check, damaged_message, sha256, List};

fn list(n: u8) -> Vec<u8> {
    let e: Vec<Entry> = (0..n).map(|i| Entry { cdhash: [i + 1; 20], hash_type: HASH_SHA256, flags: FLAG_M27AOT }).collect();
    encode(&[7; 16], &e).unwrap()
}

/// A kext collection with a slot of `room` bytes that starts with `list`.
fn kc(room: usize, list: &[u8]) -> Vec<u8> {
    let mut b = b"collection AnathemaTCSlot AnathemaAMFI: takes over the AMFI interface ".to_vec();
    b.extend(b"AnathemaTCSlot1\0");
    b.extend((room as u32).to_le_bytes());
    b.extend((list.len() as u32).to_le_bytes());
    b.extend(list);
    b.resize(b.len() + room - list.len(), 0);
    b.extend(b"after");
    b
}

#[test]
fn sha256_matches_known_answers() {
    let hex = |b: &[u8]| sha256(b).iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(hex(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn a_whole_list_is_good() {
    for n in [0, 1, 2, 200] {
        let l = list(n);
        assert_eq!(check(&kc(l.len(), &l)), List::Good(n as usize));
        assert_eq!(check(&kc(l.len() + 1000, &l)), List::Good(n as usize));
    }
}

/// The case of the test boots: one flipped bit in the list or its checksum.
#[test]
fn any_changed_byte_of_the_list_is_damage() {
    let l = list(4);
    let whole = kc(300, &l);
    let at = whole.windows(4).position(|w| w == b"ANTC").unwrap();
    for i in 0..l.len() {
        for bit in [1, 0x80] {
            let mut b = whole.clone();
            b[at + i] ^= bit;
            assert!(matches!(check(&b), List::Damaged(_)), "byte {i}");
            // the takeover alone does not notice: this collection was started before
            assert!(amfi_pairing(&b, true).is_ok());
        }
    }
    let mut b = whole.clone();
    b[at + l.len() - 1] ^= 1;
    assert_eq!(check(&b), List::Damaged("checksum does not match"));
    // room and length words
    for i in at - 8..at {
        let mut b = whole.clone();
        b[i] ^= 1;
        assert!(!matches!(check(&b), List::Good(_)) || i < at - 4, "size byte {i}");
    }
}

#[test]
fn cut_short_doubled_or_unsorted_is_damage() {
    let l = list(4);
    let whole = kc(300, &l);
    let mark = whole.windows(16).position(|w| w == b"AnathemaTCSlot1\0").unwrap();
    for end in mark + 16..mark + 24 + 300 {
        assert!(matches!(check(&whole[..end]), List::Damaged(_)), "cut at {end}");
    }
    let two = [whole.clone(), whole.clone()].concat();
    assert!(matches!(check(&two), List::Damaged(_)));
    // a right checksum over entries out of order
    let mut l = l;
    l[32] = 9;
    let n = l.len() - 32;
    let sum = sha256(&l[..n]);
    l[n..].copy_from_slice(&sum);
    assert_eq!(check(&kc(300, &l)), List::Damaged("entries not sorted or duplicated"));
}

#[test]
fn a_collection_without_a_list_is_not_damaged() {
    assert_eq!(check(&kc(300, &[])), List::Empty);
    assert_eq!(check(AMFI_TAKE_OVER_TEXT), List::NoSlot);
    assert_eq!(check(b""), List::NoSlot);
}

#[test]
fn the_message_says_what_is_wrong_and_how_to_go_on() {
    let m = damaged_message("checksum does not match");
    for part in ["\\anathema\\xkc.bin", "checksum does not match", "To start macOS again:", "install stick"] {
        assert!(m.contains(part), "{part}: {m}");
    }
}
