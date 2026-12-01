//! Any text parses into a tree that gives the text back, with every
//! diagnostic inside the text, for every profile. Nothing panics or
//! overflows the stack.
#![no_main]

use lang198x_z80_asm::{Profile, parse};

const PROFILES: [Profile; 3] = [
    Profile::PASMONEXT_0_1_3,
    Profile::SJASMPLUS_1_24_0,
    Profile::SJASMPLUS_1_24_0.with_zxnext(),
];

libfuzzer_sys::fuzz_target!(|text: &str| {
    for profile in PROFILES {
        check(text, profile);
    }
});

fn check(text: &str, profile: Profile) {
    let parse = parse(text, profile).expect("text under 4 GiB always parses");
    assert_eq!(parse.tree().text(), text);
    let root = parse.tree().root();
    let joined: String = root
        .descendants()
        .filter_map(|e| e.into_token())
        .map(|t| t.text().to_owned())
        .collect();
    assert_eq!(joined, text);
    for diagnostic in parse.diagnostics() {
        assert!(
            diagnostic.range().slice(text).is_some(),
            "a diagnostic outside the text"
        );
    }
}
