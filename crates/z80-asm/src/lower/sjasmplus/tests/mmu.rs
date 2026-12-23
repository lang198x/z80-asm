//! `MMU` and `ORG address,page`, against what SjASMPlus 1.24.0 accepted
//! and refused. The mapping is Asm198x's to do.

use super::*;
use crate::lower::{Lowered, Mapping, PastSlot, Warning};

const NEXT: &str = " device zxspectrumnext\n";

/// What the last line of `program` lowers to, or the first refusal.
fn lowers(program: &str) -> Result<Lowered, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let mut lowered = None;
    while let Some(active) = runner.next_line(&mut Numbers) {
        let line = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None);
        lowered = Some(line.map_err(|problem| problem.message().to_owned())?);
    }
    Ok(lowered.expect("a line"))
}

fn last(program: &str) -> Lowered {
    lowers(program).unwrap_or_else(|message| panic!("{program}: {message}"))
}

#[test]
fn mmu_maps_a_slot_or_a_range() {
    let mapping = |line: &str| last(&format!("{NEXT}{line}\n")).mapping.expect(line);
    let made = |first, last, page, past, address| Mapping {
        first,
        last,
        page,
        past,
        address,
    };
    for (line, expected) in [
        (" mmu 6,20", made(6, 6, 20, PastSlot::NextSlot, None)),
        (" mmu $c000,20", made(6, 6, 20, PastSlot::NextSlot, None)),
        (" mmu 0 3,4", made(0, 3, 4, PastSlot::NextSlot, None)),
        (" mmu 6 (7),20", made(6, 7, 20, PastSlot::NextSlot, None)),
        (" mmu 6 n,20", made(6, 6, 20, PastSlot::NextPage, None)),
        (" mmu 6 E , 20", made(6, 6, 20, PastSlot::Error, None)),
        (
            " mmu 6 w,20,$c000",
            made(6, 6, 20, PastSlot::Warning, Some(0xC000)),
        ),
    ] {
        assert_eq!(mapping(line), expected, "{line}");
    }
}

#[test]
fn mmu_warns_of_what_it_ignores() {
    let messages = |program: &str| -> Vec<String> {
        last(program).warned.iter().map(Warning::message).collect()
    };
    assert_eq!(
        messages(&format!("{NEXT} mmu 6 x,20\n")),
        ["[MMU] Unknown slot option (legal: e, w, n): x,20"]
    );
    assert_eq!(
        messages(&format!("{NEXT} mmu 6 7,20,$a000\n")),
        ["[MMU] Requested ORG address 0xA000 is out of range 0xC000..0xFFFF"]
    );
    assert_eq!(
        messages(" mmu 6,20\n"),
        ["MMU is allowed only in real device emulation mode (See DEVICE)"]
    );
}

#[test]
fn mappings_sjasmplus_refuses_are_refused() {
    let range = "[MMU] Slot number(s) must be in range 0..7 (or exact starting address of slot) \
                 and form a range";
    let pages = "[MMU] Requested page(s) must be in range 0..223";
    for (line, message) in [
        (" mmu", "[MMU] First slot number parsing failed"),
        (" mmu 6", "[MMU] Second slot number parsing failed"),
        (
            " mmu 6 7 n,20",
            "[MMU] Comma and page number expected after slot info",
        ),
        (" mmu 6,20,", "[MMU] address parsing failed"),
        (" mmu 8,20", range),
        (" mmu 3 1,20", range),
        (" mmu $c000 $ffff,20", range),
        (" mmu 6,999", pages),
        (" mmu 6 7,223", pages),
        (
            " org $c000,999",
            "[ORG] Page number must be in range 0..223: 999",
        ),
    ] {
        let refused = lowers(&format!("{NEXT}{line}\n")).err();
        assert_eq!(refused.as_deref(), Some(message), "{line}");
    }
}
