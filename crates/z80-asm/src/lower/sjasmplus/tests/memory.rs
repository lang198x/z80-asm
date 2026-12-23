//! `{address}` and `{b address}`, against SjASMPlus 1.24.0.

use super::*;
use crate::lower::Place;

/// What the memory here gives for a read, to tell each from the others.
fn given(address: i64, bytes: i64) -> i64 {
    address % 1000 * 10 + bytes
}

/// A device's memory, with `a` at $8000 and `b` at 5.
struct Device {
    open: bool,
    last: bool,
}

impl Known for Device {
    fn defined(&self, name: &str) -> bool {
        matches!(name, "a" | "b")
    }

    fn value(&self, name: &str) -> Option<i64> {
        match name {
            "a" => Some(0x8000),
            "b" => Some(5),
            _ => None,
        }
    }

    fn pc(&self) -> Option<i64> {
        Some(0x8000)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        match place {
            Place::Memory { address, bytes } if self.open => {
                Some(given(address.into(), bytes.into()))
            }
            _ => None,
        }
    }

    fn last_pass(&self) -> bool {
        self.last
    }
}

/// What `value` is on `known`.
fn read(value: &str, known: &Device) -> Result<i64, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let program = format!(" dw {value}\n");
    let mut runner = Runner::new(
        "main.asm",
        &program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let active = runner.next_line(&mut Plain);
    if let Some((_, problem)) = runner.diagnostics().first() {
        return Err(problem.message().to_owned());
    }
    let lowered = line(
        &active.expect("a line"),
        &profile,
        Cpu::Z80,
        known,
        &mut |_| None,
    )
    .map_err(|problem| problem.message().to_owned())?;
    match lowered.items.first().and_then(|item| item.op.as_ref()) {
        Some(Operation::Words(values)) => eval(&values[0]),
        _ => Err("not a value".to_owned()),
    }
}

#[test]
fn a_word_is_read_unless_b_and_a_blank_come_first() {
    let device = Device {
        open: true,
        last: true,
    };
    for (value, address, bytes) in [
        ("{a}", 0x8000, 2),
        ("{ a }", 0x8000, 2),
        ("{b a}", 0x8000, 1),
        ("{B a+1}", 0x8001, 1),
        ("{b}", 5, 2),
        ("{b+1}", 6, 2),
        ("{$}", 0x8000, 2),
        ("{$fffe}", 0xFFFE, 2),
        ("{b $ffff}", 0xFFFF, 1),
    ] {
        assert_eq!(read(value, &device), Ok(given(address, bytes)), "{value}");
    }
}

#[test]
fn an_address_outside_memory_is_refused() {
    let device = Device {
        open: true,
        last: true,
    };
    for value in ["{$ffff}", "{b $10000}", "{-1}"] {
        let error = read(value, &device).expect_err(value);
        assert!(
            error.starts_with("Address in {..} must fetch bytes"),
            "{error}"
        );
    }
    assert_eq!(
        read("{nope}", &device),
        Err("Label not found: nope".to_owned())
    );
    for value in ["{ b a }", "{b(a)}", "{a"] {
        assert!(read(value, &device).is_err(), "{value}");
    }
}

#[test]
fn a_name_not_defined_yet_is_0_before_the_last_pass() {
    let device = Device {
        open: true,
        last: false,
    };
    assert_eq!(read("{b nope}", &device), Ok(1));
}

#[test]
fn there_is_no_memory_without_a_device() {
    let none = Device {
        open: false,
        last: true,
    };
    assert_eq!(read("{a}", &none), Err("Syntax error: {a}".to_owned()));
}
