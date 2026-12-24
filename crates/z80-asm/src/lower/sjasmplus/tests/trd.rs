//! `EMPTYTRD` and `SAVETRD`, against what SjASMPlus 1.24.0 accepted and
//! refused. The disks themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::{FileCommand, Known, Lowered, TrDosLookup, TrDosMode, TrDosName, Warning};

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

#[test]
fn savehob_names_a_type_and_takes_a_span() {
    let num = |value| Some(Ir::Num(value));
    for (rest, header, length) in [
        ("\"name.C\",$8000,5", b"name    C", num(5)),
        ("\"verylongname.Code\",$8000,5", b"verylongC", num(5)),
        ("\"n\",$8000", b"n        ", None),
        ("n.C , $8000 , 5", b"n       C", num(5)),
        // The last dot, if a letter follows it.
        ("\"a.b.C\",$8000", b"a.b     C", None),
        ("\"n.\",$8000", b"n.       ", None),
        ("\".C\",$8000", b"        C", None),
    ] {
        let rest = rest.replace("n.C ,", "<n.C> ,");
        let done = on_device(&format!("savehob \"o\",{rest}"));
        let done = done.unwrap_or_else(|e| panic!("{rest}: {e}"));
        let command = FileCommand::Hobeta {
            name: "o".to_owned(),
            header: *header,
            start: Ir::Num(0x8000),
            length,
        };
        assert_eq!(done.file, Some(command), "{rest}");
    }
}

#[test]
fn savehob_refuses_what_sjasmplus_refuses() {
    let missing = "[SAVEHOB] Syntax error. No parameters";
    let syntax = "[SAVEHOB] Syntax error";
    for (line, message) in [
        ("savehob \"a\"", missing),
        ("savehob \"a\",,$8000,5", missing),
        ("savehob \"a\",\"\",$8000,5", syntax),
        ("savehob \"a\",\"n.C\"", missing),
        ("savehob \"a\",\"n.C\",,5", missing),
        ("savehob \"a\",\"n.C\",$8000,", syntax),
        ("savehob \"a\",\"n.C\",$8000,5,6", "Unexpected: ,6"),
        ("savehob \"\",\"n.C\",$8000", "opening file for write: "),
    ] {
        assert_eq!(on_device(line).err().as_deref(), Some(message), "{line}");
    }
    assert_eq!(
        lowers(" savehob \"a\",\"n.C\",$8000\n").err().as_deref(),
        Some("SAVEHOB only allowed in real device emulation mode (See DEVICE)")
    );
}

/// A disk with one file, `ab.C`, of 3 bytes from the second byte on.
struct Disk;

impl Known for Disk {
    fn defined(&self, _: &str) -> bool {
        false
    }

    fn value(&self, _: &str) -> Option<i64> {
        None
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }

    fn trdos_file(&self, disk: &[u8], name: &TrDosName) -> TrDosLookup {
        match (disk.len(), &name.bytes, name.long) {
            (0, ..) => TrDosLookup::NotADisk,
            (_, b"ab      C  ", false) => TrDosLookup::Found {
                offset: 1,
                length: 3,
            },
            _ => TrDosLookup::NotFound,
        }
    }
}

fn from_disk(rest: &str, known: &dyn Known) -> Result<Vec<i64>, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let program = format!(" inctrd {rest}\n");
    let mut runner = Runner::new(
        "main.asm",
        &program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let active = runner.next_line(&mut Numbers).expect("a line");
    let mut disks = |name: &str| match name {
        "d" => Some(vec![9, 1, 2, 3, 9]),
        "short" => Some(vec![9, 1]),
        "text" => Some(Vec::new()),
        _ => None,
    };
    let lowered = line(&active, &profile, Cpu::Z80, known, &mut disks)
        .map_err(|problem| problem.message().to_owned())?;
    match &lowered.items[0].op {
        Some(Operation::Bytes(bytes)) => Ok(bytes
            .iter()
            .map(|byte| match byte {
                Ir::Num(value) => *value,
                other => panic!("{other:?}"),
            })
            .collect()),
        _ => panic!("{rest}: not bytes"),
    }
}

#[test]
fn inctrd_takes_a_file_or_part_of_one() {
    for (rest, bytes) in [
        ("\"d\",\"ab.C\"", &[1, 2, 3][..]),
        ("\"d\" , <ab.C> , 1", &[2, 3]),
        ("\"d\",\"ab.C\",,2", &[1, 2]),
        ("\"d\",\"ab.C\",1,1", &[2]),
    ] {
        assert_eq!(from_disk(rest, &Disk).as_deref(), Ok(bytes), "{rest}");
    }
    let syntax = "[INCTRD] Syntax error";
    let short = "[INCTRD] File too short to cover requested offset and length";
    for (rest, message) in [
        ("\"d\"", syntax),
        ("\"d\",,", syntax),
        ("\"d\",\"\"", syntax),
        ("\"d\",\"ab.C\",", syntax),
        ("\"d\",\"ab.C\",1,", syntax),
        ("\"d\",\"ab.C\",1,2,3", "Unexpected: ,3"),
        (
            "\"d\",\"ab.C\",-1",
            "[INCTRD] Negative offset value is not allowed: -1",
        ),
        (
            "\"d\",\"ab.C\",0,-2",
            "[INCTRD] Negative length value is not allowed: -2",
        ),
        ("\"d\",\"ab.C\",3", short),
        ("\"d\",\"ab.C\",0,0", short),
        ("\"d\",\"ab.C\",1,3", short),
        ("\"none\",\"ab.C\"", "[INCTRD] Error opening file: none"),
        ("\"text\",\"ab.C\"", "TRD image read error: text"),
        ("\"short\",\"ab.C\"", "file too short: short"),
        (
            "\"d\",\"ab.Cod\"",
            "[INCTRD] File not found in TRD image: ab.Cod",
        ),
    ] {
        assert_eq!(from_disk(rest, &Disk), Err(message.to_owned()), "{rest}");
    }
    // An assembler that cannot read a disk.
    assert!(from_disk("\"d\",\"ab.C\"", &Nothing).is_err());
}
