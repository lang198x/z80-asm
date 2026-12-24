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

/// A walk in miniature: each name is defined as its line is lowered, and
/// conditions read numbers.
#[derive(Default)]
struct Table {
    names: std::cell::RefCell<std::collections::BTreeSet<String>>,
}

impl Known for Table {
    fn defined(&self, name: &str) -> bool {
        self.names.borrow().contains(name)
    }

    fn value(&self, _: &str) -> Option<i64> {
        Some(0)
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }
}

/// Reads numbers in conditions and counts, for `IF 1` and `STRUCT S, 4`.
struct Numbers;

impl Host for Numbers {
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String> {
        crate::lower::expression(expr, &Profile::SJASMPLUS_1_24_0, &Nothing)
            .map_err(|diagnostic| diagnostic.message().to_owned())
            .and_then(|ir| eval(&ir))
    }

    fn is_used(&mut self, _: Option<&str>) -> bool {
        false
    }

    /// A count it cannot read is a name with no value yet: 0, and forward.
    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        Ok(self
            .evaluate(expr)
            .map_or(Evaluated::new(0, true), |value| {
                Evaluated::new(value, false)
            }))
    }

    fn set_index(&mut self, _: &str, _: i64) -> Result<(), String> {
        Ok(())
    }
}

/// Each label `program` defines and each name it uses, in order, as
/// lowering names them on a second pass, which sees every name the first
/// defined, as the walk's later passes do; or the first refusal.
fn named(program: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let table = Table::default();
    pass(program, &table)?;
    pass(program, &table)
}

/// One pass over `program`, defining names in `table` as it goes.
fn pass(program: &str, table: &Table) -> Result<(Vec<String>, Vec<String>), String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let (mut labels, mut used) = (Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = line(&active, &profile, Cpu::Z80, table, &mut |_| None)
            .map_err(|diagnostic| diagnostic.message().to_owned())?;
        for item in lowered.items {
            if let Some(op) = &item.op {
                used.extend(names_in(op));
            }
            if let Some(label) = item.label {
                table.names.borrow_mut().insert(label.clone());
                labels.push(label);
            }
        }
    }
    Ok((labels, used))
}

/// The names `op`'s values use.
fn names_in(op: &Operation) -> Vec<String> {
    fn walk(expr: &Ir, out: &mut Vec<String>) {
        match expr {
            Ir::Sym(name) => out.push(name.clone()),
            Ir::Neg(inner) | Ir::BitNot(inner) => walk(inner, out),
            Ir::Bin(_, lhs, rhs) => {
                walk(lhs, out);
                walk(rhs, out);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    match op {
        Operation::Bytes(values) | Operation::Words(values) | Operation::Sized { values, .. } => {
            values.iter().for_each(|value| walk(value, &mut out));
        }
        Operation::Instruction { operands, .. } => {
            operands.iter().for_each(|value| walk(value, &mut out));
        }
        Operation::Equ(value) | Operation::Set(value) => walk(value, &mut out),
        _ => {}
    }
    out
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

#[test]
fn modules_qualify_labels_and_nest() {
    // Measured probes: `module qualifies its labels`, `nested modules
    // concatenate`, `ENDMOD closes as well as ENDMODULE`, `@ escapes the
    // module scope`.
    let (labels, used) = named(
        "a:\n MODULE foo\nb:\n MODULE bar\nc:\n@d:\n ENDMOD\ne:\n ENDMODULE\nf:\n db foo.bar.c\n",
    )
    .expect("it lowers");
    assert_eq!(
        labels,
        strings(&["a", "foo.b", "foo.bar.c", "d", "foo.e", "f"])
    );
    assert_eq!(used, strings(&["foo.bar.c"]));
}

#[test]
fn locals_qualify_under_the_last_plain_label() {
    // Measured probe `conditional keeps local scoping intact`: the last
    // `jr .l` reaches `second.l`, set inside the `IF`.
    let (labels, used) =
        named("first:\n.l: nop\n IF 1\nsecond:\n.l: nop\n jr .l\n ENDIF\n jr .l\n")
            .expect("it lowers");
    assert_eq!(labels, strings(&["first", "first.l", "second", "second.l"]));
    assert_eq!(used, strings(&["second.l", "second.l"]));
    // In a module the last label starts as `Module._`.
    let (labels, _) = named(" MODULE m\n.x:\n ENDMODULE\n").expect("it lowers");
    assert_eq!(labels, strings(&["m._.x"]));
}

#[test]
fn macro_locals_take_each_call_and_the_calling_module() {
    // Measured probes `macro local label, invoked twice` and `a macro
    // expands into the invoking module`.
    let (labels, used) = named(" MACRO m\n.loc djnz .loc\n ENDM\n m\n m\n").expect("it lowers");
    assert_eq!(labels, strings(&["0>loc", "1>loc"]));
    assert_eq!(used, strings(&["0>loc", "1>loc"]));
    let (labels, _) =
        named(" MACRO mk\nlbl: db 1\n ENDM\n MODULE foo\n mk\n ENDMODULE\n").expect("it lowers");
    assert_eq!(labels, strings(&["foo.lbl"]));
    // A call inside a call names its locals under both.
    let (labels, _) =
        named(" MACRO inner\n.i: nop\n ENDM\n MACRO outer\n.o: nop\n inner\n ENDM\n outer\n")
            .expect("it lowers");
    assert_eq!(labels, strings(&["0>o", "1.0>i"]));
}

#[test]
fn a_qualified_name_shadows_the_global_and_falls_back_to_it() {
    // Measured probes `qualified candidate shadows the global` and
    // `reference falls back to the global`.
    let (_, used) = named("x equ 1\n MODULE foo\nx equ 2\n db x\n ENDMODULE\n").expect("it lowers");
    assert_eq!(used, strings(&["foo.x"]));
    let (_, used) = named("y equ 1\n MODULE foo\n db y\n ENDMODULE\n").expect("it lowers");
    assert_eq!(used, strings(&["y"]));
}

#[test]
fn module_lines_are_refused_as_sjasmplus_refuses_them() {
    assert_eq!(
        named(" ENDMODULE\n").unwrap_err(),
        "ENDMODULE without MODULE"
    );
    assert_eq!(
        named(" MODULE\n").unwrap_err(),
        "[MODULE] Syntax error in <name>"
    );
    assert!(
        named(" MODULE a.b\n")
            .unwrap_err()
            .starts_with("[MODULE] Dots not allowed")
    );
}

#[test]
fn any_word_in_an_expression_is_a_name() {
    // Measured probe `column-0 mnemonics and directives are labels`, and
    // the remainder fixture's `8 MOD MOD`, 8 mod the label `MOD`.
    let (labels, used) =
        named("top nop\nnop nop\nend nop\ndb nop\n dw nop,end,db\n").expect("it lowers");
    assert_eq!(labels, strings(&["top", "nop", "end", "db"]));
    assert_eq!(used, strings(&["nop", "end", "db"]));
    let (_, used) = named("MOD equ 3\n dd 8 MOD MOD\n").expect("it lowers");
    assert_eq!(used, strings(&["MOD"]));
}

#[test]
fn temporary_labels_reach_back_and_forward() {
    // Measured probe `temporary numeric labels`: each `1B` reaches the
    // latest `1` so far, each `1F` the next, in either case.
    let (labels, used) =
        named(" jr nc,1F\n nop\n1 nop\n jr 1B\n1: nop\n djnz 1b\n jp 12F\n call 12f\n12 nop\n")
            .expect("it lowers");
    assert_eq!(labels, strings(&["1:1", "1:2", "12:1"]));
    assert_eq!(used, strings(&["1:1", "1:1", "1:2", "12:1", "12:1"]));
    // A temporary label leaves the last plain label alone.
    let (labels, _) = named("main:\n1 nop\n.x: nop\n").expect("it lowers");
    assert_eq!(labels, strings(&["main", "1:1", "main.x"]));
    // Outside a jump a reference needs its underscore, and is a value like
    // any other: `dw 1_b+1`, `dw 1_F`, `ld hl,1_b`.
    let (_, used) = named("1: nop\n dw 1_b+1\n dw 1_F\n ld hl,1_b\n1: nop\n").expect("it lowers");
    assert_eq!(used, strings(&["1:1", "1:2", "1:1"]));
}

#[test]
fn display_prints_each_value_as_its_option_asks() {
    // `dirDISPLAY`: hex by default, an option for the next value only.
    let ops = lowered(r#" display "a",5,/d,10,/a,255,/b,5,/c,65,/c,1,7"#);
    let [Operation::Diagnose { message, .. }] = ops.as_slice() else {
        panic!("one note");
    };
    assert_eq!(message, r"a0x0005100x00FF, 255%0000'0101'A''\x01'0x0007");
    // Nothing to print is no note, and the text stops at a NUL.
    assert!(lowered(r#" display """#).is_empty());
    let ops = lowered(r#" display "ab\0cd""#);
    let [Operation::Diagnose { message, .. }] = ops.as_slice() else {
        panic!("one note");
    };
    assert_eq!(message, "ab");
    assert!(refused(" display /q,1").starts_with("[DISPLAY] Syntax error, unknown option"));
    assert!(refused(" display 1,").starts_with("[DISPLAY] Expression expected"));
}

/// A name not defined yet is 0, as before SjASMPlus's last pass, and
/// `last` says whether this is that pass.
struct Early {
    last: bool,
}

impl Known for Early {
    fn defined(&self, _: &str) -> bool {
        false
    }

    fn value(&self, _: &str) -> Option<i64> {
        Some(0)
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }

    fn last_pass(&self) -> bool {
        self.last
    }
}

/// How `source`, one line, lowers with `known`: its note, or why not.
fn noted(source: &str, known: &dyn Known) -> Result<String, String> {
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
    let lowered = line(&active, &profile, Cpu::Z80, known, &mut |_| None)
        .map_err(|diagnostic| diagnostic.message().to_owned())?;
    match lowered.items.into_iter().find_map(|item| item.op) {
        Some(Operation::Diagnose { message, .. }) => Ok(message),
        _ => Err("no note".to_owned()),
    }
}

#[test]
fn a_division_by_zero_is_zero_until_the_last_pass() {
    // `DISPLAY /D,10/N` above `N equ 2` printed `> 5`: in the first pass N
    // was 0, and SjASMPlus's `ParseExpMul` made 10/0 0 with an error that
    // counts only in the last pass. `display 1/0` was refused there with
    // "Division by zero".
    let early = Early { last: false };
    assert_eq!(noted(" display /d,10/N", &early), Ok("0".to_owned()));
    assert_eq!(noted(" display /d,-(10%N)+1", &early), Ok("1".to_owned()));
    assert_eq!(noted(" display /d,10/(N/N)", &early), Ok("0".to_owned()));
    let last = Early { last: true };
    assert_eq!(
        noted(" display /d,10/N", &last),
        Err("Division by zero".to_owned())
    );
    assert_eq!(noted(" display /d,10/5", &last), Ok("2".to_owned()));
}

#[test]
fn out_c_0_is_ed_71_and_warned_of_as_unstable() {
    // Measured: `out (c),0` and `out (c), 0` are ED 71 with "[out0]", and
    // `out (c),256` too, cut to 0 with a truncation warning; `out (c),1` is
    // an illegal instruction.
    assert_eq!(written("out (c),0"), Ok("ed71".to_owned()));
    assert_eq!(written("out (c), 0"), Ok("ed71".to_owned()));
    let unstable = "'out (c),0' is unstable, on CMOS based chips it does `out (c),255`";
    assert_eq!(warned(" out (c),0"), Ok(vec![unstable.to_owned()]));
    assert_eq!(
        warned(" out (c),256"),
        Ok(vec![
            "value 0x100 is truncated to 8bit value: 0x00".to_owned(),
            unstable.to_owned()
        ])
    );
    assert!(written("out (c),1").is_err());
    // A register is the ordinary instruction.
    assert_eq!(written("out (c),a"), Ok("ed79".to_owned()));
}

#[test]
fn org_cuts_an_address_to_16_bits_with_a_warning() {
    // Measured: `org $10000` and `org -1` assemble at 0 and $FFFF, each with
    // `check16u`'s warning.
    assert_eq!(
        warned(" org $10000"),
        Ok(vec![
            "value 0x10000 is truncated to 16bit value: 0x0000".to_owned()
        ])
    );
    assert_eq!(
        warned(" org -1"),
        Ok(vec![
            "value 0xFFFFFFFF is truncated to 16bit value: 0xFFFF".to_owned()
        ])
    );
    let addresses: Vec<_> = [" org $10000", " org -1", " org $ffff"]
        .iter()
        .map(|program| match lowered(program).as_slice() {
            [Operation::Org(address)] => eval(address),
            _ => Err("one ORG".to_owned()),
        })
        .collect();
    assert_eq!(addresses, [Ok(0), Ok(0xFFFF), Ok(0xFFFF)]);
    assert_eq!(warned(" org $ffff"), Ok(Vec::new()));
}

mod breakpoints;
mod cdt;
mod device;
mod jumps;
mod label;
mod memory;
mod mmu;
mod named;
mod nex;
mod ok;
mod opt;
mod output;
mod relocate;
mod save;
mod saves;
mod sizeof;
mod snapshot;
mod structures;
mod switch;
mod tap;
mod trd;
mod words;

/// A host that lets a line make four bytes at most.
struct Tight;

impl Known for Tight {
    fn defined(&self, name: &str) -> bool {
        Nothing.defined(name)
    }

    fn value(&self, name: &str) -> Option<i64> {
        Nothing.value(name)
    }

    fn pc(&self) -> Option<i64> {
        Nothing.pc()
    }

    fn most_bytes(&self) -> Option<usize> {
        Some(4)
    }
}

#[test]
fn a_block_over_the_hosts_limit_is_refused_before_it_is_made() {
    // The last would need more memory than there is.
    for (count, fits) in [("4", true), ("5", false), ("$7FFFFFFF", false)] {
        let profile = Profile::SJASMPLUS_1_24_0;
        let text = format!(" ds {count}\n");
        let mut runner = Runner::new(
            "main.asm",
            &text,
            Vec::new(),
            |_: &str| None,
            profile,
            Defines::predefined(3, 0, 0),
        )
        .expect("a SjASMPlus profile");
        let given = runner.next_line(&mut Plain).expect("a line");
        let lowered = line(&given, &profile, Cpu::Z80, &Tight, &mut |_| None);
        assert_eq!(lowered.is_ok(), fits, "{count}");
    }
}
