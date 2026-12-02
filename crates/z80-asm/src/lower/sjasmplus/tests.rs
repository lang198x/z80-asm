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
    let profile = Profile::SJASMPLUS_1_24_0;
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

/// `ldi` or `ldd` whose operands form no fake, which SjASMPlus 1.24.0
/// assembles as the plain instruction once per operand, ignoring them:
/// `ldd bc,de` is `ldd : ldd`, yet `ldi bc,de` is refused. Under 198x's
/// decision on reference bugs, lowering refuses these rather than copy the
/// slip.
fn ignores_its_operands(line: &str, hex: &str) -> bool {
    let (mnemonic, operands) = line.split_once(' ').unwrap_or((line, ""));
    matches!(mnemonic, "ldi" | "ldd")
        && !operands.is_empty()
        && hex.len().is_multiple_of(4)
        && hex
            .as_bytes()
            .chunks(4)
            .all(|op| op == b"eda0" || op == b"eda8")
}

#[test]
fn every_measured_instruction_line_matches_sjasmplus() {
    let mut slips = 0;
    let mut wrong = Vec::new();
    let mut lines = 0;
    for row in INSTRUCTIONS.lines().filter(|row| !row.starts_with('#')) {
        let (line, hex) = row.split_once('\t').expect("a line and its bytes");
        lines += 1;
        let got = written(line);
        let right = if hex == "-" {
            got.is_err()
        } else if ignores_its_operands(line, hex) {
            slips += 1;
            got.is_err()
        } else {
            got.as_deref() == Ok(hex)
        };
        if !right {
            wrong.push(format!("{line}: SjASMPlus wrote {hex}, lowered {got:?}"));
        }
    }
    assert!(lines > 4000, "only {lines} lines");
    assert_eq!(
        slips, 65,
        "SjASMPlus's operand-ignoring `ldi` and `ldd` lines"
    );
    assert!(
        wrong.is_empty(),
        "{} of {lines} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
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
