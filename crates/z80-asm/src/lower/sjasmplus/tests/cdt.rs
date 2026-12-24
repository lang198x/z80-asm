//! `SAVECDT`, against what SjASMPlus 1.24.0 accepted and refused. The tapes
//! themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::{CpcTape, FileCommand, Lowered};

fn on(device: &str, words: &str) -> Result<Lowered, String> {
    lowers(&format!(" device {device}\n savecdt {words}\n"))
}

fn tape(words: &str) -> CpcTape {
    match on("amstradcpc464", words).map(|line| line.file) {
        Ok(Some(FileCommand::CpcTape { name, tape })) => {
            assert_eq!(name, "o");
            tape
        }
        other => panic!("{words}: {:?}", other.err()),
    }
}

fn num(value: i64) -> Option<Ir> {
    Some(Ir::Num(value))
}

#[test]
fn each_command_carries_its_values() {
    for words in ["empty \"o\"", "EMPTY \"o\"", "empty o"] {
        assert_eq!(tape(words), CpcTape::Empty, "{words}");
    }
    assert_eq!(
        tape("basic \"o\",\"a,b\",$8000,3"),
        CpcTape::Basic {
            name: "a,b".to_owned(),
            start: Ir::Num(0x8000),
            length: Ir::Num(3),
        }
    );
    let code = |entry| CpcTape::Code {
        name: "n".to_owned(),
        start: Ir::Num(0x8000),
        length: Ir::Num(3),
        entry,
    };
    assert_eq!(tape("code \"o\",\"n\",$8000,3"), code(None));
    assert_eq!(tape("CODE \"o\",<n>,$8000,3,$8001"), code(num(0x8001)));
    let headless = |sync, format| CpcTape::Headless {
        start: Ir::Num(0x8000),
        length: Ir::Num(3),
        sync,
        format,
    };
    assert_eq!(tape("headless \"o\",$8000,3"), headless(None, None));
    assert_eq!(
        tape("headless \"o\",$8000,3,$aa,1"),
        headless(num(0xAA), num(1))
    );
}

#[test]
fn full_takes_a_start_a_mode_and_seventeen_colours() {
    let full = |start, mode, colours: &[i64]| CpcTape::Full {
        start,
        mode,
        colours: colours.iter().copied().map(Ir::Num).collect(),
    };
    assert_eq!(tape("full \"o\""), full(None, None, &[]));
    assert_eq!(tape("full \"o\",1,2"), full(num(1), num(2), &[]));
    assert_eq!(
        tape("full \"o\",1,0,26,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16"),
        full(
            num(1),
            num(0),
            &[26, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        )
    );
}

#[test]
fn lines_sjasmplus_refuses_are_refused() {
    let unknown = "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)";
    let no_name = "[SAVECDT] CDT file name is empty";
    let full = "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>\
                [,<border>[,<ink0>...<ink15>]]]]";
    let basic = "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>";
    let code = "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>\
                [,<customstartaddress>]";
    let headless = "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>\
                    [,<sync>[,<format>]]";
    for (words, message) in [
        ("", unknown),
        ("Empty \"o\"", unknown),
        ("foo \"o\"", unknown),
        ("\"o\"", unknown),
        ("empty", no_name),
        ("full \"\"", no_name),
        ("empty \"o\",1", "Unexpected: ,1"),
        ("full \"o\",", full),
        ("full \"o\",1,", full),
        (
            "full \"o\",1,0,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17",
            full,
        ),
        ("full \"o\",1,,1", "Unexpected: ,,1"),
        ("basic \"o\"", basic),
        ("basic \"o\",\"n\"", basic),
        ("basic \"o\",\"n\",1", basic),
        ("basic \"o\",\"n\",1,2,3", basic),
        ("basic \"o\",n,1,2", basic),
        ("code \"o\",\"n\",1,2,", code),
        ("code \"o\",\"n\",1,2,3,4", code),
        ("headless \"o\",1", headless),
        ("headless \"o\",1,2,3,", headless),
        ("headless \"o\",1,2,3,0,5", headless),
        ("headless \"o\",1,2,,1", "Unexpected: ,,1"),
    ] {
        let refused = on("amstradcpc464", words).err();
        assert_eq!(refused.as_deref(), Some(message), "{words}");
    }
    let device = "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode";
    for other in ["zxspectrum48", "amstradcpcplus", "none"] {
        let refused = on(other, "empty \"o\"").err();
        assert_eq!(refused.as_deref(), Some(device), "{other}");
    }
}
