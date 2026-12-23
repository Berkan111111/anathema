use anathema_xboot::stops::{Log, ALL, DAMAGED};

#[test]
fn every_page_fits_the_text_console_in_plain_words() {
    for stop in ALL {
        let page = stop.to_string();
        assert!(!stop.todo.is_empty());
        for line in page.lines() {
            assert!(line.len() <= 79, "{line}");
        }
        for bad in [';', '\u{2013}', '\u{2014}', '\\'] {
            assert!(!page.contains(bad), "{bad} in {page}");
        }
        for word in ["kext", "kernel", "ESP", "UEFI", "panic", "error"] {
            assert!(!page.contains(word), "{word} in {page}");
        }
    }
}

#[test]
fn every_way_of_installing_again_says_that_it_erases() {
    for stop in ALL {
        let page = stop.to_string();
        assert!(!page.contains("install again") || page.contains("erases"), "{page}");
    }
}

#[test]
fn the_log_keeps_the_reason_and_the_advice_on_two_lines() {
    let line = Log(&DAMAGED, "not a 64-bit mach-o").to_string();
    assert_eq!(line.lines().count(), 2);
    assert!(line.contains("not a 64-bit mach-o") && line.contains("Restart the PC"));
}
