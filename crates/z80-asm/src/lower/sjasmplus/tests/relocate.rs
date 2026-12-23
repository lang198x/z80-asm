//! The relocation directives, against what SjASMPlus 1.24.0 accepted and
//! refused. Which values move is Asm198x's to work out.

use super::*;
use crate::lower::{Lowered, Place, Relocation, Warning};

/// A line in a relocated block.
struct Relocated;

impl Known for Relocated {
    fn defined(&self, _: &str) -> bool {
        true
    }

    fn value(&self, _: &str) -> Option<i64> {
        Some(0x1000)
    }

    fn pc(&self) -> Option<i64> {
        Some(0x2000)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        (place == Place::Relocating).then_some(1)
    }
}

/// What `text`, one line, lowers to, or why it is refused.
fn lowers(text: &str) -> Result<Lowered, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        &format!("{text}\n"),
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let active = runner.next_line(&mut Numbers).expect("a line");
    line(&active, &profile, Cpu::Z80, &Relocated, &mut |_| None)
        .map_err(|problem| problem.message().to_owned())
}

fn relocation(text: &str) -> Option<Relocation> {
    lowers(text)
        .unwrap_or_else(|message| panic!("{text}: {message}"))
        .relocation
}

#[test]
fn the_directives_say_what_they_do() {
    let start = |high| Some(Relocation::Start { high });
    let table = |subtract| Some(Relocation::Table { subtract });
    assert_eq!(relocation(" relocate_start"), start(false));
    assert_eq!(relocation(" RELOCATE_START ; why"), start(false));
    assert_eq!(relocation(" relocate_start high"), start(true));
    assert_eq!(relocation(" .relocate_end"), Some(Relocation::End));
    assert_eq!(relocation(" relocate_table"), table(0));
    assert_eq!(relocation(" relocate_table $1000"), table(0x1000));
    assert_eq!(relocation(" relocate_table -$1000"), table(-0x1000));
}

#[test]
fn what_follows_a_directive_is_refused() {
    let table = "[RELOCATE_TABLE] Syntax error in <subtract_offset>: ";
    for (text, message) in [
        (" relocate_start foo", "Unexpected: foo".to_owned()),
        (" relocate_end bar", "Unexpected: bar".to_owned()),
        (" relocate_table 5,6", "Unexpected: ,6".to_owned()),
        (" relocate_table ,", format!("{table},")),
    ] {
        assert_eq!(lowers(text).err(), Some(message), "{text}");
    }
}

#[test]
fn norel_fixes_a_value() {
    let words = |text: &str| match lowers(text).expect(text).items.remove(0).op {
        Some(Operation::Words(values)) => values,
        _ => panic!("{text}: not words"),
    };
    assert_eq!(words(" dw norel name"), [Ir::Num(0x1000)]);
    assert_eq!(words(" dw norel $"), [Ir::Num(0x2000)]);
    assert_ne!(words(" dw name"), [Ir::Num(0x1000)]);
}

#[test]
fn an_align_with_a_value_warns() {
    let warned = |text| lowers(text).expect(text).warned;
    assert_eq!(warned(" align 1"), [Warning::RelocatedAlign]);
    assert_eq!(warned(" align"), []);
}

#[test]
fn a_value_used_as_the_line_is_read_is_handed_on() {
    assert_eq!(lowers(" abyte name 1").expect("abyte").fixed.len(), 1);
    assert!(lowers(" disp name").expect("disp").displaces.is_some());
}

/// The values `program` assigns.
fn assigned(program: &str) -> Vec<Ir> {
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
    let mut values = Vec::new();
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = line(&active, &profile, Cpu::Z80, &Relocated, &mut |_| None)
            .unwrap_or_else(|problem| panic!("{program}: {}", problem.message()));
        for item in lowered.items {
            if let Some(Operation::Equ(value) | Operation::Set(value)) = item.op {
                values.push(value);
            }
        }
    }
    values
}

#[test]
fn an_assignment_reads_local_names_under_the_label_before_it() {
    for word in ["equ", "=", "defl"] {
        let values = assigned(&format!("one: nop\n.at: nop\ntwo {word} .at\n"));
        assert_eq!(values, [Ir::Sym("one.at".to_owned())], "{word}");
    }
}
