//! `EMPTYTRD` and `SAVETRD`, against what SjASMPlus 1.24.0 accepted and
//! refused. The disks themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::{FileCommand, Lowered, TrDosMode, TrDosName, Warning};

fn on_device(line: &str) -> Result<Lowered, String> {
    lowers(&format!(" device zxspectrum48\n {line}\n"))
}

fn ids(lowered: &Lowered) -> Vec<Option<&'static str>> {
    lowered.warned.iter().map(Warning::id).collect()
}

#[test]
fn emptytrd_takes_a_label_and_no_device() {
    for (line, expected, warnings) in [
        ("emptytrd \"o\"", *b"        ", 0),
        ("emptytrd \"o\",\"label\"", *b"label   ", 0),
        ("emptytrd \"o\",lab", *b"lab     ", 0),
        ("emptytrd \"o\",\"123456789\"", *b"12345678", 1),
    ] {
        let done = lowers(&format!(" {line}\n")).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(done.warned.len(), warnings, "{line}");
        let command = FileCommand::EmptyTrDos {
            name: "o".to_owned(),
            label: expected,
        };
        assert_eq!(done.file, Some(command), "{line}");
    }
}

#[test]
fn savetrd_reads_its_mode_and_values() {
    let num = |value| Some(Ir::Num(value));
    let asked = |mode, autostart, program_length| FileCommand::TrDos {
        disk: "o".to_owned(),
        name: TrDosName {
            bytes: *b"a       B  ",
            long: false,
        },
        mode,
        start: num(0x8000),
        length: num(3),
        autostart,
        program_length,
    };
    for (rest, expected) in [
        ("\"a.B\",$8000,3", asked(TrDosMode::Add, None, None)),
        ("|\"a.B\",$8000,3", asked(TrDosMode::Replace, None, None)),
        ("| \"a.B\",$8000,3", asked(TrDosMode::Replace, None, None)),
        ("&\"a.B\",$8000,3", asked(TrDosMode::Append, None, None)),
        ("<a.B>,$8000,3,10", asked(TrDosMode::Add, num(10), None)),
        (
            "\"a.B\",$8000,3,10,2",
            asked(TrDosMode::Add, num(10), num(2)),
        ),
    ] {
        let done = on_device(&format!("savetrd \"o\",{rest}"));
        let done = done.unwrap_or_else(|e| panic!("{rest}: {e}"));
        assert_eq!(done.file, Some(expected), "{rest}");
        assert_eq!(ids(&done), [], "{rest}");
    }
}

#[test]
fn names_are_eight_letters_and_one_or_three() {
    let long = Some("trdext3");
    for (name, bytes, is_long, warnings) in [
        ("abcdefghij.C", *b"abcdefghC  ", false, vec![]),
        ("a.b.C", *b"a.b     C  ", false, vec![]),
        (".C", *b"        C  ", false, vec![]),
        ("a.#", *b"a       #  ", false, vec![]),
        ("a", *b"a          ", false, vec![Some("trdext")]),
        ("a.c", *b"a       c  ", false, vec![Some("trdext")]),
        ("a.CO", *b"a       CO ", true, vec![long]),
        ("a.CODE", *b"a       COD", true, vec![long]),
        ("a.BAS", *b"a       BAS", false, vec![long, Some("trdextb")]),
    ] {
        let done = on_device(&format!("savetrd \"o\",\"{name}\",0,1")).expect("a file");
        assert_eq!(ids(&done), warnings, "{name}");
        let Some(FileCommand::TrDos { name: given, .. }) = done.file else {
            panic!("{name}: no file");
        };
        let expected = TrDosName {
            bytes,
            long: is_long,
        };
        assert_eq!(given, expected, "{name}");
        let adding = on_device(&format!("savetrd \"o\",&\"{name}\",0,1")).expect("a file");
        assert_eq!(ids(&adding), [], "{name}");
    }
}

#[test]
fn lines_sjasmplus_refuses_are_refused() {
    let no_name = "[SAVETRD] No filename";
    let no_length = "[SAVETRD] Syntax error. No length";
    let no_address = "[SAVETRD] Syntax error. No address";
    let wrong = "[SAVETRD] Syntax error";
    for (line, message) in [
        ("emptytrd", "[EMPTYTRD] Syntax error"),
        ("emptytrd \"\"", "[EMPTYTRD] Syntax error"),
        ("emptytrd \"o\",", "[EMPTYTRD] Syntax error, empty label"),
        (
            "emptytrd \"o\",\"\"",
            "[EMPTYTRD] Syntax error, empty label",
        ),
        ("emptytrd \"o\",\"a\",1", "Unexpected: ,1"),
        ("emptytrd \"o\" 1", "Unexpected: 1"),
        ("savetrd \"o\"", "[SAVETRD] Syntax error. No parameters"),
        ("savetrd \"o\",", no_name),
        ("savetrd \"o\",,$8000,3", no_name),
        ("savetrd \"o\",\"\",$8000,3", no_name),
        ("savetrd \"o\",\"a.C\"", no_address),
        ("savetrd \"o\",a.C,$8000,3", no_address),
        ("savetrd \"o\",\"a.C\" $8000,3", no_address),
        ("savetrd \"o\",\"a.C\",", no_length),
        ("savetrd \"o\",\"a.C\",$8000", no_length),
        ("savetrd \"o\",\"a.B\",$8000,3,", wrong),
        ("savetrd \"o\",\"a.B\",$8000,3,1,", wrong),
        ("savetrd \"o\",\"a.B\",$8000,3,1,2,3", "Unexpected: ,3"),
        (
            "savetrd \"o\",&\"a.C\",$8000,5,1",
            "[SAVETRD] Autostart is not used here",
        ),
    ] {
        assert_eq!(on_device(line).err().as_deref(), Some(message), "{line}");
    }
    let device = "SAVETRD only allowed in real device emulation mode (See DEVICE)";
    let refused = lowers(" savetrd \"o\",\"a.C\",0,1\n").err();
    assert_eq!(refused.as_deref(), Some(device));
}
