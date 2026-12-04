//! SjASMPlus's word operators and `?name`, read by the runner and lowered,
//! against what SjASMPlus 1.24.0 wrote and warned of for each.

use super::*;

/// `x` is defined, as 3, and nothing else is.
struct HasX;

impl Known for HasX {
    fn defined(&self, name: &str) -> bool {
        name == "x"
    }

    fn value(&self, name: &str) -> Option<i64> {
        (name == "x").then_some(3)
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }
}

/// The values the one data line `source` writes, with `known`.
fn values(source: &str, known: &dyn Known) -> Result<Vec<i64>, String> {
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
    let active = runner.next_line(&mut Plain).ok_or("no line")?;
    let lowered = line(&active, &profile, Cpu::Z80, known, &mut |_| None)
        .map_err(|diagnostic| diagnostic.message().to_owned())?;
    let mut values = Vec::new();
    for op in lowered.items.iter().filter_map(|item| item.op.as_ref()) {
        if let Operation::Bytes(each) | Operation::Words(each) = op {
            for value in each {
                values.push(
                    value
                        .eval_with(&|name| known.value(name), known.pc(), 0)
                        .map_err(|error| error.to_string())?,
                );
            }
        }
    }
    Ok(values)
}

/// Asserts `source` reads `label` as a label, which here is undefined.
/// SjASMPlus says "Label not found" in its last pass.
fn reads_label(source: &str, label: &str) {
    let found = written(source);
    assert!(
        found
            .as_ref()
            .is_err_and(|message| message.contains(&format!("`{label}`"))),
        "{source}: {found:?}"
    );
}

fn ok(bytes: &str) -> Result<String, String> {
    Ok(bytes.to_owned())
}

#[test]
fn abs_and_u16_take_what_follows_a_break() {
    assert_eq!(written("db abs -5"), ok("05"));
    assert_eq!(written("db abs(-5)"), ok("05"));
    assert_eq!(written("db abs 5"), ok("05"));
    assert_eq!(written("db 1+abs -5"), ok("06"));
    assert_eq!(written("db abs(-1)*2"), ok("02"));
    // The most negative number is its own `abs`.
    assert_eq!(written("dd abs $80000000"), ok("00000080"));
    assert_eq!(written("dw u16 -1"), ok("ffff"));
    assert_eq!(written("dw u16(-1)"), ok("ffff"));
    assert_eq!(written("dd u16 $12345"), ok("45230000"));
    // With no break after it, the word is a label.
    reads_label("db abs-5", "abs");
    reads_label("db u16-1", "u16");
    reads_label("db low-5", "low");
    assert!(written("db abs").is_err());
}

#[test]
fn norel_takes_a_primary_only() {
    assert_eq!(written("db norel 5"), ok("05"));
    assert_eq!(written("db norel(5)"), ok("05"));
    assert_eq!(written("db norel(1)+1"), ok("02"));
    assert_eq!(written("db -norel 1"), ok("ff"));
    // `norel -5` is the label `norel` minus 5.
    reads_label("db norel -5", "norel");
    reads_label("db norel", "norel");
}

#[test]
fn pair_makes_a_word_of_two_bytes() {
    assert_eq!(written("dw pair(1,2)"), ok("0201"));
    assert_eq!(written("dw pair (1,2)"), ok("0201"));
    assert_eq!(written("dw pair(1,-1)"), ok("ff01"));
    assert_eq!(written("dw pair(300,2)"), ok("022c"));
    assert_eq!(
        warned(" dw pair(300,400)"),
        Ok(vec![
            "value 0x12C is truncated to 8bit value: 0x2C".to_owned(),
            "value 0x190 is truncated to 8bit value: 0x90".to_owned(),
        ])
    );
    for refused in ["dw pair 1,2", "dw pair", "db pair(1,2,3)", "db pair(1)"] {
        assert!(written(refused).is_err(), "{refused}");
    }
}

#[test]
fn exist_asks_whether_a_label_is_defined() {
    assert_eq!(values("db exist x", &HasX), Ok(vec![-1]));
    assert_eq!(values("db EXIST x", &HasX), Ok(vec![-1]));
    assert_eq!(values("db exist(x)", &HasX), Ok(vec![-1]));
    assert_eq!(values("db exist (x)", &HasX), Ok(vec![-1]));
    assert_eq!(values("db exist x+1", &HasX), Ok(vec![0]));
    assert_eq!(values("db exist(y)", &HasX), Ok(vec![0]));
    // Without a name after it, or in a mixed case, it is a label.
    for refused in ["db exist", "db exist 3", "db Exist x", "db exist ?x"] {
        assert!(values(refused, &HasX).is_err(), "{refused}");
    }
}

#[test]
fn a_question_mark_reads_the_name_and_is_warned_of() {
    assert_eq!(values("db ?x", &HasX), Ok(vec![3]));
    assert_eq!(values("db norel ?x", &HasX), Ok(vec![3]));
    let deprecated = |rest: &str| {
        format!("?<symbol> operator is deprecated and will be removed in v2.x: {rest}")
    };
    assert_eq!(warned(" db ?x+1 ; c"), Ok(vec![deprecated("?x+1")]));
    assert_eq!(
        warned(" db ?x , 2,?x"),
        Ok(vec![deprecated("?x , 2,?x"), deprecated("?x")])
    );
    assert_eq!(warned(" ld a,?x"), Ok(vec![deprecated("?x")]));
}

#[test]
fn a_decimal_part_is_read_and_thrown_away() {
    for (source, bytes) in [
        ("db 1.5", "01"),
        ("db 2+1.5", "03"),
        ("db %1.1", "01"),
        ("db 0x1.8", "01"),
        ("db $1.8", "01"),
        ("db 0b1.1", "01"),
        ("db 1.0", "01"),
        ("db 1_0.5", "0a"),
        ("db 1.5'0", "01"),
        ("ld a,1.5", "3e01"),
        ("db 4294967295.9", "ff"),
    ] {
        assert_eq!(written(source), ok(bytes), "{source}");
    }
    let ignored = |rest: &str| Ok(vec![format!("decimal part is ignored: {rest}")]);
    assert_eq!(warned(" db 1.5, 2 ; c"), ignored("1.5, 2"));
    assert_eq!(warned(" db 2+1.5"), ignored("1.5"));
    assert_eq!(warned(" db %1.1"), ignored("%1.1"));
    assert_eq!(warned(" db $1.8"), ignored("$1.8"));
    assert_eq!(
        warned(" db 1.00000000000000000001"),
        ignored("1.00000000000000000001")
    );
    // A zero decimal part is warned of only under `decimalz`, which is off.
    assert_eq!(warned(" db 1.0"), Ok(Vec::new()));
    // Its digits must be in the number's base, and a suffix letter that
    // sets the base leaves the `.` outside the number.
    for refused in ["db 1.5h", "db 1.a", "db 12h.5", "db 1.", "db 1.5.5"] {
        assert!(written(refused).is_err(), "{refused}");
    }
}

#[test]
fn dg_warns_of_mixed_ones_and_of_zero_as_one() {
    // Measured: `dg "11xx0000"` warned of both, in this order; `dg ----xxxx`
    // of neither. SjASMPlus gives each once an assembly, which its
    // assembler keeps.
    assert_eq!(
        warned(" dg \"11xx0000\""),
        Ok(vec![
            "[DG] multiple characters used for 'ones'".to_owned(),
            "[DG] character '0' in DG works as value 1".to_owned(),
        ])
    );
    assert_eq!(warned(" dg ----xxxx"), Ok(Vec::new()));
    assert_eq!(
        warned(" dg 0000----"),
        Ok(vec!["[DG] character '0' in DG works as value 1".to_owned()])
    );
    assert!(crate::warning::Warning::DgZero.is_once());
}
