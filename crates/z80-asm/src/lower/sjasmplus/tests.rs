//! Data lines read by the SjASMPlus runner and lowered, against the bytes
//! SjASMPlus 1.24.0 wrote for each.

use std::collections::BTreeMap;

use asm198x_ir::{Expr as Ir, Operation};

use crate::ast::Expr;
use crate::expand::sjasmplus::{Defines, Evaluated, Host, Runner};
use crate::lower::{Cpu, Known, line};
use crate::measured_sjasmplus::SJASMPLUS_DATA;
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
        let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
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
                _ => return Err("not data".to_owned()),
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
