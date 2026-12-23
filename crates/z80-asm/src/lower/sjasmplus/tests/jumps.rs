//! Jumps to labels named like registers, against SjASMPlus 1.24.0.

use super::*;

/// Says every name is a label.
struct Labels;

impl Known for Labels {
    fn defined(&self, _: &str) -> bool {
        true
    }

    fn value(&self, _: &str) -> Option<i64> {
        Some(0)
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }
}

/// The labels `instruction` names, or why it is refused.
fn labels(instruction: &str) -> Result<Vec<String>, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let program = format!(" {instruction}\n");
    let mut runner = Runner::new(
        "main.asm",
        &program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let active = runner.next_line(&mut Plain).expect("a line");
    let lowered = line(&active, &profile, Cpu::Z80, &Labels, &mut |_| None)
        .map_err(|problem| problem.message().to_owned())?;
    let mut names = Vec::new();
    for item in lowered.items {
        if let Some(op) = item.op {
            asm198x_ir::ast::map_syms(op, &mut |name| {
                names.push(name.clone());
                Ir::Sym(name)
            });
        }
    }
    Ok(names)
}

#[test]
fn a_jumps_target_is_a_label_whatever_its_name() {
    for (instruction, label) in [
        ("call b", "b"),
        ("call (hl)", "hl"),
        ("call nz,ix", "ix"),
        ("jr sp", "sp"),
        ("jr c,c", "c"),
        ("djnz (c)", "c"),
        ("jp nz,hl", "hl"),
        ("jp m,m", "m"),
        ("jp nz,(hl)", "hl"),
    ] {
        assert_eq!(
            labels(instruction),
            Ok(vec![label.to_owned()]),
            "{instruction}"
        );
    }
}

#[test]
fn jp_alone_takes_the_address_registers() {
    for instruction in ["jp hl", "jp ix", "jp IY", "jp (hl)"] {
        assert_eq!(labels(instruction), Ok(Vec::new()), "{instruction}");
    }
    assert!(labels("jp bc").is_err());
}

#[test]
fn a_condition_needs_a_target() {
    for instruction in ["jr c", "jr po", "call nz", "jp m", "call [hl]", "jr [hl]"] {
        assert!(labels(instruction).is_err(), "{instruction}");
    }
}
