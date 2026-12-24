//! Labels with an offset, `label+1` and `label+*`, against SjASMPlus
//! 1.24.0.

use super::*;
use crate::lower::{Size, label_size};

/// How far past its address the first label in `program` is.
fn offset(program: &str) -> Result<i64, String> {
    let profile = Profile::SJASMPLUS_1_24_0.with_zxnext();
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let mut first = None;
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = line(&active, &profile, Cpu::Z80N, &Nothing, &mut |_| None)
            .map_err(|problem| problem.message().to_owned())?;
        if active.line().label().is_some() {
            first.get_or_insert(lowered.label_offset);
        }
    }
    if let Some((_, problem)) = runner.diagnostics().first() {
        return Err(problem.message().to_owned());
    }
    Ok(first.expect("a label"))
}

#[test]
fn a_digit_puts_a_label_that_far_past_its_address() {
    for (program, bytes) in [
        ("s: nop\n", 0),
        ("s+0: nop\n", 0),
        ("s+1: ld a,5\n", 1),
        ("s+9 nop\n", 9),
        ("s+1\n", 1),
        ("s+1 equ 5\n", 1),
        ("s+2=5\n", 2),
        ("@s+1: nop\n", 1),
        ("s+1:nop:nop\n", 1),
    ] {
        assert_eq!(offset(program), Ok(bytes), "{program}");
    }
}

#[test]
fn a_star_puts_a_label_on_the_instructions_value() {
    for (instruction, bytes) in [
        ("ld a,12", 1),
        ("ld (hl),12", 1),
        ("ld ixl,12", 2),
        ("ld (ix+5),12", 3),
        ("ld hl,1234", 1),
        ("ld iy,1234", 2),
        ("ld hl,(1234)", 1),
        ("ld bc,(1234)", 2),
        ("ld (1234),a", 1),
        ("ld (1234),sp", 2),
        ("add a,12", 1),
        ("cp 12", 1),
        ("jp nz,1234", 1),
        ("call 1234", 1),
        ("jr 5", 1),
        ("djnz 5", 1),
        ("nextreg 12,34", 3),
        ("add hl,1234", 2),
        ("test 12", 2),
        // The first instruction with a value, of several on one line.
        ("ld b,1,c,2", 1),
        ("ld a,b,c,2", 1),
    ] {
        assert_eq!(
            offset(&format!("s+*: {instruction}\n")),
            Ok(bytes),
            "{instruction}"
        );
    }
}

#[test]
fn a_star_needs_an_instruction_with_a_value() {
    for rest in [
        " nop",
        " ld a,b",
        " inc (ix+5)",
        " ld a,(ix+5)",
        " out (12),a",
        " in a,(12)",
        " rst 8",
        " im 1",
        " bit 3,a",
        " set 3,(ix+5)",
        " push 1234",
        " nextreg 12,a",
        " db 5",
        " ds 5",
        " cpl : ld a,14",
        "",
        " equ 5",
        "\n ld a,5",
    ] {
        assert_eq!(
            offset(&format!("s+*:{rest}\n")),
            Err("unresolved smart-SMC symbol (no significant target)".to_owned()),
            "{rest}"
        );
    }
}

#[test]
fn some_names_take_no_offset() {
    for (program, what) in [
        ("1+1: nop\n", "Temporary label"),
        ("1+*: ld a,5\n", "Temporary label"),
        ("m+1 macro\n endm\n", "Macro name"),
        (" struct t\na db 0\n ends\ns+1 t\n", "Structure instance"),
    ] {
        assert_eq!(
            offset(program),
            Err(format!("{what} can't use SMC-offset")),
            "{program}"
        );
    }
}

#[test]
fn a_label_with_an_offset_has_no_size() {
    let sized = |program: &str| {
        let mut runner = Runner::new(
            "main.asm",
            program,
            Vec::new(),
            |_: &str| None,
            Profile::SJASMPLUS_1_24_0,
            Defines::default(),
        )
        .expect("a program");
        let active = runner.next_line(&mut Numbers).expect("a line");
        label_size(&active).expect("a label").size
    };
    assert_eq!(sized("s+1: ld a,5\n"), Size::None);
    assert_eq!(sized("s+*: ld a,5\n"), Size::None);
    assert_eq!(sized("s+0: ld a,5\n"), Size::Counted);
}

#[test]
fn a_conditions_name_is_a_labels_outside_a_jump() {
    for name in ["s", "p", "m", "z", "nz", "po", "ns"] {
        for instruction in ["ld hl,", "ld a,", "ld b,", "add a,", "ld ix,"] {
            let source = format!(" {instruction}{name}\n");
            assert!(offset(&format!("x:{source}")).is_ok(), "{source}");
        }
        assert!(offset(&format!("x: jp {name},5\n")).is_ok(), "{name}");
    }
}
