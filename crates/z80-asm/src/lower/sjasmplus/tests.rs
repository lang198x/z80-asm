//! Data lines read by the SjASMPlus runner and lowered, against the bytes
//! SjASMPlus 1.24.0 wrote for each.

use std::collections::BTreeMap;

use asm198x_ir::{Expr as Ir, Operation};

use crate::ast::Expr;
use crate::expand::sjasmplus::{Defines, Evaluated, Host, Runner};
use crate::lower::{Cpu, Known, line};
use crate::measured_sjasmplus::{SJASMPLUS_DATA, SJASMPLUS_WARNINGS};
use crate::profile::Profile;

/// A runner host for single lines with no conditions or repeats.
struct Plain;

impl Host for Plain {
    fn evaluate(&mut self, _: &Expr) -> Result<i64, String> {
        Err("no conditions here".to_owned())
    }

    fn is_used(&mut self, _: Option<&str>) -> bool {
        false
    }

    fn evaluate_repeat(&mut self, _: &Expr) -> Result<Evaluated, String> {
        Err("no repeats here".to_owned())
    }

    fn set_index(&mut self, _: &str, _: i64) -> Result<(), String> {
        Ok(())
    }
}

/// Nothing is defined, at address 0.
struct Nothing;

impl Known for Nothing {
    fn defined(&self, _: &str) -> bool {
        false
    }

    fn value(&self, _: &str) -> Option<i64> {
        None
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }
}

fn eval(expr: &Ir) -> Result<i64, String> {
    expr.eval(&BTreeMap::new(), 0, 0)
        .map_err(|error| error.to_string())
}

/// The bytes `source` writes as SjASMPlus's runner hands it over and
/// lowering lowers it, or why it writes none.
fn written(source: &str) -> Result<String, String> {
    written_with(source, Cpu::Z80)
}

/// As [`written`], for `cpu`.
fn written_with(source: &str, cpu: Cpu) -> Result<String, String> {
    let profile = if cpu == Cpu::Z80N {
        Profile::SJASMPLUS_1_24_0.with_zxnext()
    } else {
        Profile::SJASMPLUS_1_24_0
    };
    let text = format!(" {source}\n");
    let mut runner = Runner::new(
        "main.asm",
        &text,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let mut bytes = Vec::new();
    while let Some(active) = runner.next_line(&mut Plain) {
        let lowered = line(&active, &profile, cpu, &Nothing, &mut |_| None)
            .map_err(|diagnostic| diagnostic.message().to_owned())?;
        for op in lowered.items.iter().filter_map(|item| item.op.as_ref()) {
            match op {
                Operation::Bytes(values) => {
                    for value in values {
                        bytes.push((eval(value)? & 0xFF) as u8);
                    }
                }
                Operation::Words(values) => {
                    for value in values {
                        bytes.extend(((eval(value)? & 0xFFFF) as u16).to_le_bytes());
                    }
                }
                Operation::Sized { width, values, .. } => {
                    for value in values {
                        let value = eval(value)?.to_le_bytes();
                        bytes.extend(&value[..usize::from(*width)]);
                    }
                }
                other => {
                    let pc = i64::try_from(bytes.len()).unwrap_or(0);
                    bytes.extend(
                        crate::lower::encode::encode_at(other, &|_| None, pc)
                            .ok_or("an instruction that does not encode")?,
                    );
                }
            }
        }
    }
    if let Some((_, diagnostic)) = runner.diagnostics().first() {
        return Err(diagnostic.message().to_owned());
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[test]
fn every_measured_data_line_writes_sjasmpluss_bytes() {
    let wrong: Vec<String> = SJASMPLUS_DATA
        .iter()
        .filter_map(|&(source, expected)| {
            let got = written(source);
            let right = match expected {
                Some(hex) => got.as_deref() == Ok(hex),
                None => got.is_err(),
            };
            (!right).then(|| format!("{source}: SjASMPlus wrote {expected:?}, lowered {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} wrong:\n{}",
        wrong.len(),
        SJASMPLUS_DATA.len(),
        wrong.join("\n")
    );
}

/// Every instruction line measured on SjASMPlus 1.24.0, with its bytes or
/// `-` where SjASMPlus refused it.
const INSTRUCTIONS: &str = include_str!("measured-instructions.tsv");

/// The same, for the Z80N.
const NEXT_INSTRUCTIONS: &str = include_str!("measured-next-instructions.tsv");

#[test]
fn every_measured_instruction_line_matches_sjasmplus() {
    let (lines, wrong) = measured(INSTRUCTIONS, Cpu::Z80);
    assert!(lines > 4000, "only {lines} lines");
    assert!(
        wrong.is_empty(),
        "{} of {lines} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn every_measured_z80n_line_matches_sjasmplus() {
    let (lines, wrong) = measured(NEXT_INSTRUCTIONS, Cpu::Z80N);
    assert!(lines > 30, "only {lines} lines");
    assert!(
        wrong.is_empty(),
        "{} of {lines} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// How many of `table`'s lines there are, and those lowered for `cpu`
/// other than as SjASMPlus wrote them.
fn measured(table: &str, cpu: Cpu) -> (usize, Vec<String>) {
    let mut wrong = Vec::new();
    let mut lines = 0;
    for row in table.lines().filter(|row| !row.starts_with('#')) {
        let (line, hex) = row.split_once('\t').expect("a line and its bytes");
        lines += 1;
        let got = written_with(line, cpu);
        let right = if hex == "-" {
            got.is_err()
        } else {
            got.as_deref() == Ok(hex)
        };
        if !right {
            wrong.push(format!("{line}: SjASMPlus wrote {hex}, lowered {got:?}"));
        }
    }
    (lines, wrong)
}

#[test]
fn a_value_needed_now_says_what_sjasmplus_says() {
    // On the last pass SjASMPlus refuses `ds later` with "Label not found:
    // later", and `ds 1/0` with "Division by zero".
    assert_eq!(
        written("ds later"),
        Err("Label not found: later".to_owned())
    );
    assert!(written("ds 1/0").is_err_and(|message| message.contains("zero")));
}

/// The warnings lowering gives for `text`, as SjASMPlus's runner hands its
/// lines over, or why it refuses them.
fn warned(text: &str) -> Result<Vec<String>, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let text = format!("{text}\n");
    let mut runner = Runner::new(
        "main.asm",
        &text,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let mut warnings = Vec::new();
    while let Some(active) = runner.next_line(&mut Plain) {
        let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
            .map_err(|diagnostic| diagnostic.message().to_owned())?;
        warnings.extend(lowered.warnings());
    }
    Ok(warnings)
}

#[test]
fn every_measured_literal_warning_is_given() {
    let wrong: Vec<String> = SJASMPLUS_WARNINGS
        .iter()
        .filter_map(|&(text, expected)| {
            let got = warned(text);
            (got != Ok(expected.iter().map(|&w| w.to_owned()).collect()))
                .then(|| format!("{text}: SjASMPlus gives {expected:?}, lowered {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} wrong:\n{}",
        wrong.len(),
        SJASMPLUS_WARNINGS.len(),
        wrong.join("\n")
    );
}

/// The operations `source`, one line, lowers to.
fn lowered(source: &str) -> Vec<Operation> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let text = format!("{source}\n");
    let mut runner = Runner::new(
        "main.asm",
        &text,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("the runner starts");
    let active = runner.next_line(&mut Plain).expect("one line");
    line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
        .expect("it lowers")
        .items
        .into_iter()
        .filter_map(|item| item.op)
        .collect()
}

#[test]
fn assert_waits_for_the_last_pass_and_quotes_the_line_as_sjasmplus_does() {
    // Measured on SjASMPlus 1.24.0: `assert 0, "x"` fails with
    // `[ASSERT] Assertion failed:  0, "x"`, the space after the keyword
    // kept, and nothing after the comma is read.
    let ops = lowered(r#" assert 0, "x""#);
    let [
        Operation::Assert {
            cond,
            fatal,
            message,
        },
    ] = ops.as_slice()
    else {
        panic!("one assertion");
    };
    assert_eq!(eval(cond), Ok(0));
    assert!(*fatal);
    assert_eq!(message, r#"[ASSERT] Assertion failed:  0, "x""#);
}

#[test]
fn a_byte_is_handed_on_whole_for_the_assembler_to_cut() {
    // SjASMPlus warns `value 0x12C is truncated to 8bit value: 0x2C`, which
    // only the assembler can give once the value is known: lowering keeps
    // 300, where PasmoNext's lowering keeps its low byte.
    let ops = lowered(" ld a,300");
    let [Operation::Instruction { operands, .. }] = ops.as_slice() else {
        panic!("one instruction");
    };
    assert_eq!(operands.iter().map(eval).collect::<Vec<_>>(), [Ok(300)]);
    let ops = lowered(" db 300");
    let [Operation::Bytes(bytes)] = ops.as_slice() else {
        panic!("one data line");
    };
    assert_eq!(eval(&bytes[0]), Ok(300));
}

/// Why `source`, one line, is refused.
fn refused(source: &str) -> String {
    let profile = Profile::SJASMPLUS_1_24_0;
    let text = format!("{source}\n");
    let mut runner = Runner::new(
        "main.asm",
        &text,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("the runner starts");
    let active = runner.next_line(&mut Plain).expect("one line");
    match line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None) {
        Ok(_) => panic!("{source} lowered"),
        Err(diagnostic) => diagnostic.message().to_owned(),
    }
}

#[test]
fn org_defines_its_label_at_the_address_before_it() {
    // Measured on SjASMPlus 1.24.0: ` org 5` then `x org 7` then `dw x`
    // writes 5, so the label comes first, then the new address.
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        "x org 7\n",
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("the runner starts");
    let active = runner.next_line(&mut Plain).expect("one line");
    let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None).expect("it lowers");
    let [first, second] = lowered.items.as_slice() else {
        panic!("a label, then the origin");
    };
    assert_eq!(first.label.as_deref(), Some("x"));
    assert!(first.op.is_none());
    assert!(second.label.is_none());
    let Some(Operation::Org(address)) = &second.op else {
        panic!("an origin");
    };
    assert_eq!(eval(address), Ok(7));
    // Measured: anything after the address is refused.
    assert!(refused(" org 5,1").starts_with("Unexpected"));
    assert!(refused(" org").starts_with("[ORG] Syntax error"));
}

#[test]
fn align_takes_a_power_of_two_and_skips_without_a_fill() {
    // Measured on SjASMPlus 1.24.0: `align` alone is 4, a fill byte fills,
    // and the modulus is a power of two from 1 to 32768.
    for (source, modulus, fill) in [
        (" align", 4, &[][..]),
        (" align 1", 1, &[]),
        (" align 32768", 32768, &[]),
        (" align 4,$ff", 4, &[0xFF]),
    ] {
        let ops = lowered(source);
        let [
            Operation::AlignTo {
                modulus: m,
                fill: f,
            },
        ] = ops.as_slice()
        else {
            panic!("{source}: one alignment");
        };
        assert_eq!((*m, f.as_slice()), (modulus, fill), "{source}");
    }
    for source in [" align 3", " align 0", " align -4", " align 65536"] {
        assert!(
            refused(source).starts_with("[ALIGN] Illegal align:"),
            "{source}"
        );
    }
    for source in [" align 4,256", " align 4,-1"] {
        assert!(
            refused(source).starts_with("[ALIGN] Illegal align fill-byte"),
            "{source}"
        );
    }
    assert!(refused(" align 4,1,2").starts_with("Unexpected"));
}

#[test]
fn equ_defines_once_and_defl_and_equals_again() {
    for (source, again) in [
        ("x equ 5", false),
        ("x .equ 5", false),
        ("x defl 5", true),
        ("x .defl 5", true),
        ("x = 5", true),
    ] {
        let ops = lowered(source);
        match (ops.as_slice(), again) {
            ([Operation::Equ(value)], false) | ([Operation::Set(value)], true) => {
                assert_eq!(eval(value), Ok(5), "{source}");
            }
            _ => panic!("{source}"),
        }
    }
    // Measured: a name is needed, and one value.
    assert!(refused(" equ 5").starts_with("Unrecognized instruction"));
    assert!(refused("x equ").starts_with("Expression error"));
}
