//! SjASMPlus expressions lowered and then evaluated by `asm198x-ir`'s own
//! evaluator, against values measured on SjASMPlus 1.24.0.

use super::*;
use crate::ast::{Line, SourceFile, Statement};
use crate::measured_sjasmplus::SJASMPLUS_EXPRESSIONS;
use crate::parse;

/// Nothing is defined.
struct Nothing;

impl Known for Nothing {
    fn defined(&self, _: &str) -> bool {
        false
    }

    fn value(&self, _: &str) -> Option<i64> {
        None
    }

    fn pc(&self) -> Option<i64> {
        None
    }
}

/// The value of `source` as a `dd` operand, or why it has none: refused in
/// parsing, lowering or evaluation.
fn value_of(source: &str) -> Result<i64, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let text = format!(" dd {source}\n");
    let parse = parse(&text, profile).map_err(|error| format!("{error:?}"))?;
    if let Some(diagnostic) = parse.diagnostics().first() {
        return Err(format!("{diagnostic:?}"));
    }
    let line: Line = SourceFile::cast(parse.tree().root())
        .and_then(|file| file.lines().next())
        .ok_or("no line")?;
    let Some(Statement::Directive(directive)) = line.statement() else {
        return Err("not a directive".to_owned());
    };
    let operands: Vec<_> = directive.operands().collect();
    let [operand] = operands.as_slice() else {
        return Err(format!("{} operands", operands.len()));
    };
    let expr = operand.expr().ok_or("no expression")?;
    let ir = lower(&expr, &profile, &Nothing).map_err(|problem| problem.message)?;
    ir.eval_with(&|_| None, Some(0), 0)
        .map_err(|error| error.to_string())
}

#[test]
fn every_measured_expression_has_sjasmpluss_value() {
    let wrong: Vec<String> = SJASMPLUS_EXPRESSIONS
        .iter()
        .filter_map(|&(source, expected)| {
            let got = value_of(source);
            let right = match expected {
                Some(value) => got == Ok(i64::from(value)),
                None => got.is_err(),
            };
            (!right).then(|| format!("{source}: SjASMPlus gives {expected:?}, lowered {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} wrong:\n{}",
        wrong.len(),
        SJASMPLUS_EXPRESSIONS.len(),
        wrong.join("\n")
    );
}

#[test]
fn pasmonexts_profile_keeps_pasmonexts_meaning() {
    // The same expression, through the shared entry point: `$FFFF` for
    // PasmoNext, which keeps 16 bits, and -1 for SjASMPlus.
    struct Nothing;
    impl crate::lower::Known for Nothing {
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
    let value = |profile: Profile| {
        let parse = parse(" dw 1 = 1\n", profile).expect("parses");
        let line: Line = SourceFile::cast(parse.tree().root())
            .and_then(|file| file.lines().next())
            .expect("a line");
        let Some(Statement::Directive(directive)) = line.statement() else {
            panic!("a directive");
        };
        let expr = directive
            .operands()
            .next()
            .and_then(|o| o.expr())
            .expect("an operand");
        crate::lower::expr::lower(&expr, &profile, &Nothing)
            .expect("lowers")
            .eval_with(&|_| None, Some(0), 0)
            .expect("evaluates")
    };
    assert_eq!(value(Profile::PASMONEXT_0_1_3), 0xFFFF);
    assert_eq!(value(Profile::SJASMPLUS_1_24_0), -1);
}
