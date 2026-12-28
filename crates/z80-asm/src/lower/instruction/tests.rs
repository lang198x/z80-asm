//! Instructions lowered, then encoded the way the back end encodes them, and
//! compared with what PasmoNext 0.1.3 wrote.

use std::collections::HashMap;

use super::*;
use crate::ast::{Line, SourceFile, Statement};
use crate::lower::encode::encode;
use crate::parse;

/// Nothing defined, at address 0, as the sweep was measured.
struct AtZero;

impl Known for AtZero {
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

/// Symbols defined further on: unknown while lowering, known when the back
/// end encodes, as in PasmoNext's second pass.
struct Later(HashMap<&'static str, i64>);

impl Known for Later {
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

/// The bytes the back end would write for `source` at address 0, or `None`
/// if any stage rejects it.
fn assemble(source: &str, cpu: Cpu) -> Option<Vec<u8>> {
    lowered(source, cpu, &AtZero).and_then(|l| encode(&l.op, &|_| None))
}

/// `source` lowered, or `None` if parsing or lowering rejects it.
fn lowered(source: &str, cpu: Cpu, known: &dyn Known) -> Option<Lowered> {
    lowered_in(source, cpu, known, Profile::PASMONEXT_0_1_3)
}

/// `source` lowered under `profile`, or `None` if parsing or lowering
/// rejects it.
fn lowered_in(source: &str, cpu: Cpu, known: &dyn Known, profile: Profile) -> Option<Lowered> {
    let text = format!(" {source}\n");
    let parse = parse(&text, profile).ok()?;
    if !parse.diagnostics().is_empty() {
        return None;
    }
    let line: Line = SourceFile::cast(parse.tree().root())?.lines().next()?;
    let Some(Statement::Instruction(instruction)) = line.statement() else {
        return None;
    };
    lower(&instruction, &profile, cpu, known).ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The measuring script, whose vocabulary the sweep test uses.
const SCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scripts/measure-instructions.py"
));

/// What PasmoNext accepted, with its bytes.
const MEASURED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/pasmonext-0.1.3-instructions.tsv"
));

/// The mnemonics and operand vocabulary, read from the script.
fn script_lists() -> (Vec<String>, Vec<String>) {
    let between = |start: &str, end: &str| {
        let from = SCRIPT.find(start).expect("the list is in the script") + start.len();
        let to = from + SCRIPT[from..].find(end).expect("the list ends");
        SCRIPT[from..to].to_owned()
    };
    let mnemonics = between("MNEMONICS = \"\"\"", "\"\"\"")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    // The list ends with `"]`; items such as `"[hl]"` hold a `]` of their own.
    let vocab = between("VOCAB = [", "\"]")
        .split(',')
        .map(|word| word.trim().trim_matches('"').to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    (mnemonics, vocab)
}

/// What PasmoNext accepted with `--bracket`, with its bytes.
const MEASURED_BRACKET: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/pasmonext-0.1.3-instructions-bracket.tsv"
));

/// Every swept line lowered under `profile` and encoded, against `measured`:
/// the lines that differ.
fn sweep(profile: Profile, measured: &str) -> Vec<String> {
    let measured: HashMap<&str, &str> = measured
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .collect();
    let (mnemonics, vocab) = script_lists();
    assert_eq!(mnemonics.len(), 91);
    assert_eq!(vocab.len(), 55);
    let mut lines = 0;
    let mut wrong = Vec::new();
    for mnemonic in &mnemonics {
        let mut sources = vec![mnemonic.clone()];
        sources.extend(vocab.iter().map(|a| format!("{mnemonic} {a}")));
        for a in &vocab {
            sources.extend(vocab.iter().map(|b| format!("{mnemonic} {a},{b}")));
        }
        for source in sources {
            lines += 1;
            let ours = lowered_in(&source, Cpu::Z80N, &AtZero, profile)
                .and_then(|l| encode(&l.op, &|_| None))
                .map(|bytes| hex(&bytes));
            let theirs = measured.get(source.as_str()).map(|hex| (*hex).to_owned());
            if ours != theirs {
                wrong.push(format!("{source}: PasmoNext {theirs:?}, lowered {ours:?}"));
            }
        }
    }
    assert_eq!(lines, 280_371);
    wrong
}

/// Every swept line gets PasmoNext's verdict and bytes, its bugs included.
fn assert_swept(profile: Profile, measured: &str) {
    let wrong = sweep(profile, measured);
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn every_swept_line_gets_pasmonexts_verdict_and_bytes() {
    assert_swept(Profile::PASMONEXT_0_1_3, MEASURED);
}

#[test]
fn with_brackets_only_every_swept_line_gets_pasmonexts_verdict_and_bytes() {
    assert_swept(
        Profile::PASMONEXT_0_1_3.with_brackets_only(),
        MEASURED_BRACKET,
    );
}

/// Measured on PasmoNext 0.1.3 at org 0, with `fwd` defined as the value
/// given on a line after the instruction; `None` where it rejected it.
const LATER: &[(&str, i64, Option<&str>)] = &[
    // The bit number is evaluated with the line, so it may come later.
    ("bit fwd,a", 3, Some("cb5f")),
    ("bit fwd,(ix+1)", 3, Some("ddcb015e")),
    ("bit fwd,a", 8, None),
    ("bit fwd,a", 9, None),
    // These are evaluated in the first pass, so it may not.
    ("rst fwd", 8, None),
    ("im fwd", 1, None),
    ("push 1+fwd", 1, None),
    ("add hl,fwd", 1, None),
    ("nextreg fwd,a", 1, None),
    ("test 1+fwd", 1, None),
    // Ordinary values may.
    ("nextreg 1,fwd", 2, Some("ed910102")),
    ("ld a,fwd", 5, Some("3e05")),
    ("jr fwd", 202, None),
    ("ld (ix+fwd),a", 200, None),
];

#[test]
fn values_defined_further_on_follow_pasmonexts_passes() {
    for &(source, fwd, expected) in LATER {
        let symbols = Later(HashMap::from([("fwd", fwd)]));
        let got = lowered(source, Cpu::Z80N, &symbols)
            .and_then(|l| encode(&l.op, &|name| symbols.0.get(name).copied()))
            .map(|bytes| hex(&bytes));
        assert_eq!(got.as_deref(), expected, "{source} with fwd = {fwd}");
    }
}

#[test]
fn index_displacements_have_pasmonexts_limits() {
    // `parsedesp` in PasmoNext 0.1.3, measured with ` ld a,(ix<d>)`.
    for (displacement, expected) in [
        ("+127", Some("dd7e7f")),
        ("+128", None),
        ("-128", Some("dd7e80")),
        ("-129", None),
        ("+0FF80h", Some("dd7e80")),
        ("+0FF7Fh", None),
        ("-0FF81h", Some("dd7e7f")),
        ("-0FF80h", None),
        ("-0FFFFh", Some("dd7e01")),
        ("+0FFFFh", Some("dd7eff")),
        ("+(0-1)", Some("dd7eff")),
    ] {
        let source = format!("ld a,(ix{displacement})");
        let got = assemble(&source, Cpu::Z80N).map(|b| hex(&b));
        assert_eq!(got.as_deref(), expected, "{source}");
    }
}

#[test]
fn a_parenthesised_value_is_a_value_only_where_no_address_fits() {
    // Measured on PasmoNext 0.1.3 at org 0.
    for (source, expected) in [
        ("ld b,(1)+1", Some("0602")),
        ("add a,(1)+1", Some("c602")),
        ("cp (1)+1", Some("fe02")),
        ("ld (hl),(1)+1", Some("3602")),
        ("ld (ix+1),(1)+1", Some("dd360102")),
        ("jp nz,(1)+1", Some("c20200")),
        ("call (1)+1", Some("cd0200")),
        ("jr (1)+1", Some("1800")),
        ("djnz (1)+1", Some("1000")),
        ("ld a,(1)+1", None),
        ("ld hl,(1)+1", None),
        ("in a,(1)+1", None),
        ("ld b,(1)", Some("0601")),
        ("im (1)", Some("ed56")),
        ("rst (8)", Some("cf")),
        ("jp (1234h)", None),
        ("jp (1)+1", None),
    ] {
        let got = assemble(source, Cpu::Z80N).map(|b| hex(&b));
        assert_eq!(got.as_deref(), expected, "{source}");
    }
}

/// The Next's opcodes: every form in `isa198x`'s Next set, and the ones
/// PasmoNext writes that it lacks.
fn is_next(bytes: &[u8]) -> bool {
    let extra: &[&[u8]] = &[
        &[0xED, 0x25],
        &[0xED, 0x26],
        &[0xED, 0x31],
        &[0xED, 0x34],
        &[0xED, 0x8A],
        &[0xED, 0x8B],
        &[0xED, 0x98],
        &[0xED, 0xB6],
    ];
    z80::NEXT
        .instructions
        .iter()
        .flat_map(|i| i.forms)
        .any(|f| bytes.starts_with(f.opcode))
        || extra.iter().any(|op| bytes.starts_with(op))
}

#[test]
fn a_plain_z80_takes_everything_but_the_nexts_instructions() {
    for line in MEASURED.lines().filter(|l| !l.starts_with('#')) {
        let Some((source, measured)) = line.split_once('\t') else {
            continue;
        };
        let z80 = assemble(source, Cpu::Z80).map(|b| hex(&b));
        let bytes: Vec<u8> = (0..measured.len() / 2)
            .filter_map(|i| u8::from_str_radix(&measured[2 * i..2 * i + 2], 16).ok())
            .collect();
        if is_next(&bytes) {
            assert_eq!(z80, None, "{source} is a Next instruction");
        } else {
            assert_eq!(z80.as_deref(), Some(measured), "{source}");
        }
    }
}

#[test]
fn what_is_right_assembles_without_a_warning() {
    // Beside the bugs in `COPIED_BUGS`, the same instructions written
    // correctly assemble, and say nothing.
    for source in [
        "add hl,1234h",
        "add hl,a",
        "ld hl,sp",
        "ld b,ixh",
        "ld ixh,ixl",
        "sll (ix+5)",
    ] {
        let lowered =
            lowered(source, Cpu::Z80N, &AtZero).unwrap_or_else(|| panic!("{source} is rejected"));
        assert_eq!(lowered.warnings().next(), None, "{source}");
    }
}

#[test]
fn each_quirk_is_named_for_a_tool_that_ports_the_source() {
    let quirks = |source: &str| {
        lowered(source, Cpu::Z80N, &AtZero)
            .map(|l| l.quirks)
            .unwrap_or_default()
    };
    for source in ["ld b,(1)+1", "jp nz,(1234h)"] {
        assert_eq!(quirks(source), [Quirk::ParenthesisedValue], "{source}");
    }
    assert_eq!(
        quirks("ld b,(12h)"),
        [Quirk::ParenthesisedValue, Quirk::LooksLikeAnAddress]
    );
    // Lines another assembler reads the same way carry none.
    for source in [
        "ld a,(12h)",
        "ld b,12h",
        "ret nz",
        "jp (hl)",
        "add hl,a",
        "ld (ix+5),12h",
    ] {
        assert!(quirks(source).is_empty(), "{source}");
    }
    // Each of PasmoNext's bugs is one too.
    for (source, _, quirk) in COPIED_BUGS {
        assert!(quirks(source).contains(quirk), "{source}");
    }
}

/// `source`'s rejection message under `profile`, if lowering rejects it.
fn rejection_in(source: &str, profile: Profile) -> Option<String> {
    let text = format!(" {source}\n");
    let parse = parse(&text, profile).ok()?;
    let line: Line = SourceFile::cast(parse.tree().root())?.lines().next()?;
    let Some(Statement::Instruction(instruction)) = line.statement() else {
        return None;
    };
    lower(&instruction, &profile, Cpu::Z80N, &AtZero)
        .err()
        .map(|problem| problem.message)
}

/// PasmoNext 0.1.3's obvious bugs, which lowering copies: each line, the
/// bytes PasmoNext wrote for it, measured at org 0, and the quirk that says
/// what it did.
pub(super) const COPIED_BUGS: &[(&str, &str, Quirk)] = &[
    ("ret a", "c9", Quirk::RetIgnoresOperand),
    ("ret 5", "c9", Quirk::RetIgnoresOperand),
    ("push 1234h,b", "ed8a3412", Quirk::PushIgnoresRest),
    ("push 1234h", "ed8a3412", Quirk::PushLowByteFirst),
    ("sbc hl,a", "ed31", Quirk::AssembledAsAddHlA),
    ("add hl,a,a", "ed31", Quirk::AddIgnoresRest),
    ("add hl,a,nn,mm", "ed31", Quirk::AddIgnoresRest),
    ("add ix,a,a", "ed31", Quirk::AddIgnoresRest),
    ("adc hl,a,(ix+1)", "ed31", Quirk::AddIgnoresRest),
    ("adc hl,a", "ed31", Quirk::AssembledAsAddHlA),
    ("sbc hl,1234h", "ed343412", Quirk::AssembledAsAddHlNn),
    ("add ix,1234h", "ed343412", Quirk::AssembledAsAddHlNn),
    ("ld de,sp", "ed25", Quirk::AssembledAsLdHlSp),
    ("ld h,iyl", "fd65", Quirk::IndexHalfForHOrL),
    ("ld h,ixh", "dd64", Quirk::IndexHalfForHOrL),
    ("ld iyl,l", "fd6d", Quirk::IndexHalfForHOrL),
    ("ld (hl),ixh", "dd74", Quirk::NoDisplacement),
    ("set 7,ixl", "ddcbfd", Quirk::NoDisplacement),
    ("bit 0,ixh", "ddcb44", Quirk::NoDisplacement),
    ("rl ixh", "ddcb14", Quirk::NoDisplacement),
];

#[test]
fn pasmonext_ignores_lexed_text_after_the_nexts_accumulator_and_numeric_push() {
    for (cases, quirk) in [
        (
            &[
                ("add hl,a a", "ed31"),
                ("add hl,a,", "ed31"),
                ("add hl,a )", "ed31"),
                ("add hl,a,1+", "ed31"),
                ("add hl,a+1", "ed31"),
                ("add ix,a )", "ed31"),
                ("sbc hl,a )", "ed31"),
            ][..],
            Quirk::AddIgnoresRest,
        ),
        (
            &[
                ("push 5 6", "ed8a0500"),
                ("push 5,", "ed8a0500"),
                ("push 5+1, )", "ed8a0600"),
            ][..],
            Quirk::PushIgnoresRest,
        ),
    ] {
        for &(source, bytes) in cases {
            let result = lowered(source, Cpu::Z80N, &AtZero).expect(source);
            let encoded = encode(&result.op, &|_| None).expect(source);
            assert_eq!(hex(&encoded), bytes, "{source}");
            assert!(result.quirks.contains(&quirk), "{source}");
            assert!(assemble(source, Cpu::Z80).is_none(), "{source}");
        }
    }
    for source in ["add hl,a )", "push 5,"] {
        assert!(
            lowered_in(
                source,
                Cpu::Z80N,
                &AtZero,
                Profile::SJASMPLUS_1_24_0.with_zxnext()
            )
            .is_none()
        );
    }
}

#[test]
fn rejects_errors_in_the_tokens_or_in_the_operands_pasmonext_reads() {
    for source in [
        "add hl,a,^",
        "add hl,a,\"abc",
        "add bc,a extra",
        "push 5+ )",
        "push hl, )",
        "push label )",
        "push (5) )",
        "push 5 ^",
    ] {
        assert_eq!(assemble(source, Cpu::Z80N), None, "{source}");
    }
}

#[test]
fn pasmonexts_bugs_are_copied_with_a_warning_saying_so() {
    let measured: HashMap<&str, &str> = MEASURED
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    for &(source, bytes, ref quirk) in COPIED_BUGS {
        // The sweep measured most of these; the rest were measured alone.
        if let Some(theirs) = measured.get(source) {
            assert_eq!(*theirs, bytes, "{source}: the recorded bytes");
        }
        assert_eq!(
            assemble(source, Cpu::Z80N).map(|b| hex(&b)).as_deref(),
            Some(bytes),
            "{source}"
        );
        let lowered = lowered(source, Cpu::Z80N, &AtZero).expect("copied");
        let warning = quirk.warning().expect("a bug warns");
        assert!(warning.contains("PasmoNext 0.1.3"), "{source}: {warning}");
        assert!(lowered.warnings().any(|w| w == warning), "{source}");
    }
}

#[test]
fn sjasmplus_refuses_what_pasmonext_miscompiles() {
    // SjASMPlus's own measurements decide what it takes, and the shared
    // lowering refuses PasmoNext's bugs for it.
    for &(source, _, _) in COPIED_BUGS {
        if source.starts_with("push") {
            continue;
        }
        assert!(
            rejection_in(source, Profile::SJASMPLUS_1_24_0).is_some(),
            "{source}"
        );
    }
}

/// The accepted lines PasmoNext 0.1.3 gave no warning under `--w8080`.
const QUIET_8080: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/pasmonext-0.1.3-8080.tsv"
));

#[test]
fn the_8080_warning_falls_on_the_z80s_additions() {
    let quiet: Vec<&str> = QUIET_8080
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let mut wrong = Vec::new();
    for line in MEASURED.lines().filter(|line| !line.starts_with('#')) {
        let Some((source, _)) = line.split_once('\t') else {
            continue;
        };
        // Lines PasmoNext refused have no warning to give.
        let Some(lowered) = lowered(source, Cpu::Z80N, &AtZero) else {
            continue;
        };
        let theirs = quiet.contains(&source);
        if is_8080(&lowered.op, Cpu::Z80N) != theirs {
            wrong.push(source);
        }
    }
    assert!(wrong.is_empty(), "the warning differs on {wrong:?}");
}

/// Measured on PasmoNext 0.1.3 with `--bracket`, at org 0; `None` where it
/// rejected the line.
const BRACKETS_ONLY: &[(&str, Option<&str>)] = &[
    ("ld a,(1)+1", Some("3e02")),
    ("jp (1)+1", Some("c30200")),
    ("ld a,(1+1)", Some("3e02")),
    ("ld b,(12h)", Some("0612")),
    ("ld [hl],(5)", Some("3605")),
    ("add a,(3)*2", Some("c606")),
    ("ld hl,(5)+1", Some("210600")),
    ("ex [sp],hl", Some("e3")),
    ("call (5)", Some("cd0500")),
    ("ld a,[(1)+1]", Some("3a0200")),
    ("out [(1)],a", Some("d301")),
    ("rst (8)", Some("cf")),
    ("im (1)", Some("ed56")),
    ("bit (1),a", Some("cb4f")),
    ("ld [ix+(1)],a", Some("dd7701")),
    ("djnz ($)", Some("10fe")),
    ("ld (1)+1,a", None),
    ("push (5)", None),
    ("ex (sp),hl", None),
    ("ld b,[12h]", None),
];

#[test]
fn with_brackets_only_parentheses_only_group() {
    let profile = Profile::PASMONEXT_0_1_3.with_brackets_only();
    for (source, bytes) in BRACKETS_ONLY {
        let lowered = lowered_in(source, Cpu::Z80N, &AtZero, profile);
        let ours = lowered
            .as_ref()
            .and_then(|l| encode(&l.op, &|_| None))
            .map(|b| hex(&b));
        assert_eq!(ours.as_deref(), *bytes, "{source}");
        // Grouping is not a quirk where parentheses mean nothing else.
        assert!(lowered.is_none_or(|l| l.quirks.is_empty()), "{source}");
    }
}

/// The accepted lines PasmoNext 0.1.3 warned "looks like a non existent
/// instruction" about.
const LOOKS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/pasmonext-0.1.3-looks.tsv"
));

/// More lines measured on PasmoNext 0.1.3, with `fwd` defined after them,
/// and whether it gave the warning.
const LOOKS_MORE: &[(&str, bool)] = &[
    ("ld b,(1)+(2)", true),
    ("ld b,((1))", true),
    ("ld b,(1+1)", true),
    ("add a,(1)*(2)", true),
    ("sub (5)", true),
    ("ld (hl),(5)", true),
    ("ld ixh,(5)", true),
    ("ld b,(1) ; c", true),
    ("ld b,(fwd)", true),
    ("ld b,(1)+1", false),
    ("ld b,-(1)", false),
    ("ld (ix+1),(5)", false),
    ("ld a,(5)", false),
    ("ld hl,(5)", false),
    ("out (5),a", false),
    ("call (5)", false),
    ("im (1)", false),
    ("rst (8)", false),
    ("djnz ($)", false),
    ("bit (1),a", false),
];

#[test]
fn a_parenthesised_byte_warns_where_pasmonext_warns() {
    let warns = |source: &str| {
        lowered(source, Cpu::Z80N, &Later(HashMap::from([("fwd", 3)])))
            .unwrap_or_else(|| panic!("{source} is rejected"))
            .warnings()
            .any(|w| w == "looks like a non existent instruction")
    };
    let measured: Vec<&str> = LOOKS.lines().filter(|l| !l.starts_with('#')).collect();
    let mut wrong = Vec::new();
    for line in MEASURED.lines().filter(|l| !l.starts_with('#')) {
        let Some((source, _)) = line.split_once('\t') else {
            continue;
        };
        if lowered(source, Cpu::Z80N, &AtZero).is_some()
            && warns(source) != measured.contains(&source)
        {
            wrong.push(source);
        }
    }
    for (source, theirs) in LOOKS_MORE {
        if warns(source) != *theirs {
            wrong.push(source);
        }
    }
    assert!(wrong.is_empty(), "the warning differs on {wrong:?}");
    // Where only brackets mark an address, parentheses only group.
    let brackets = Profile::PASMONEXT_0_1_3.with_brackets_only();
    let lowered = lowered_in("ld b,(12h)", Cpu::Z80N, &AtZero, brackets).expect("lowers");
    assert_eq!(lowered.warnings().count(), 0);
}

#[test]
fn only_the_nexts_add_hl_a_ignores_what_follows() {
    // PasmoNext 0.1.3 rejects each of these at the second comma.
    for source in [
        "add bc,a,a",
        "add de,a,a",
        "add hl,bc,bc",
        "add hl,5,6",
        "add ix,5,6",
    ] {
        assert_eq!(assemble(source, Cpu::Z80N), None, "{source}");
    }
    assert_eq!(assemble("add hl,a,a", Cpu::Z80), None);
}

#[test]
fn a_hash_and_dollar_number_goes_wherever_a_number_does() {
    // Measured on PasmoNext 0.1.3. The Next's routines check for a number
    // token, so it has to be one token and not an expression.
    for (source, bytes) in [
        ("jp c,#$1234", "da3412"),
        ("ld ixl,#$12", "dd2e12"),
        ("ld a,(#$1234)", "3a3412"),
        ("ld (ix+#$1),#$2", "dd360102"),
        ("add bc,#$1234", "ed363412"),
        ("add hl,#$1234", "ed343412"),
        ("nextreg #$12,#$12", "ed911212"),
        ("nextreg #$12,a", "ed9212"),
        ("push #$1234", "ed8a3412"),
        ("test #$12", "ed2712"),
    ] {
        assert_eq!(
            assemble(source, Cpu::Z80N).map(|b| hex(&b)).as_deref(),
            Some(bytes),
            "{source}"
        );
    }
}
