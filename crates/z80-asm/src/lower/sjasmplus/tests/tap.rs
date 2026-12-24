//! `EMPTYTAP` and `SAVETAP`, against what SjASMPlus 1.24.0 accepted and
//! refused. The tapes themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::{FileCommand, TapBlock, TapHeader};

fn block(words: &str) -> Result<TapBlock, String> {
    let program = format!(" device zxspectrum48\n savetap \"o\",{words}\n");
    match lowers(&program)?.file {
        Some(FileCommand::Tap { name, block }) => {
            assert_eq!(name, "o");
            Ok(block)
        }
        other => panic!("{words}: {other:?}"),
    }
}

fn num(value: i64) -> Option<Ir> {
    Some(Ir::Num(value))
}

#[test]
fn emptytap_takes_a_name_and_no_device() {
    for words in ["\"o\"", "o", "<o>"] {
        let file = lowers(&format!(" emptytap {words}\n")).expect(words).file;
        let name = "o".to_owned();
        assert_eq!(file, Some(FileCommand::EmptyTap { name }), "{words}");
    }
    for words in ["", "\"\"", "\"o\",1"] {
        assert!(lowers(&format!(" emptytap {words}\n")).is_err(), "{words}");
    }
}

#[test]
fn each_kind_carries_its_values() {
    let name = || "n,1".to_owned();
    let made = |words: &str| block(words).unwrap_or_else(|why| panic!("{words}: {why}"));
    let of = |header, length| TapBlock {
        header,
        start: Ir::Num(0x8000),
        length,
    };
    let code = |load, last| TapHeader::Code {
        name: name(),
        load,
        last,
    };
    assert_eq!(
        made("CODE,\"n,1\",$8000,2,5"),
        of(code(num(5), None), num(2))
    );
    assert_eq!(
        made("code , <n,1> , $8000 , 2 , 5 , 6"),
        of(code(num(5), num(6)), num(2))
    );
    let basic = |autostart, program_length| TapHeader::Basic {
        name: name(),
        autostart,
        program_length,
    };
    assert_eq!(
        made("BASIC,'n,1',$8000,2,10,1"),
        of(basic(num(10), num(1)), num(2))
    );
    for (word, characters) in [("NUMBERS", false), ("chars", true)] {
        let header = TapHeader::Array {
            name: name(),
            characters,
            variable: num(3),
        };
        // The value after the variable is read and ignored.
        assert_eq!(
            made(&format!("{word},\"n,1\",$8000,2,3,7")),
            of(header, num(2))
        );
    }
    let bare = |flag| TapHeader::None { flag };
    assert_eq!(made("HEADLESS,$8000"), of(bare(None), None));
    assert_eq!(made("headless,$8000,2,7"), of(bare(num(7)), num(2)));
}

#[test]
fn savetap_refuses_what_sjasmplus_does() {
    let start = "[SAVETAP] Syntax error. Missing start address";
    for (words, why) in [
        (
            "CODE,\"\",$8000,2",
            "[SAVETAP] Syntax error in tape file name",
        ),
        ("CODE,\"n\"", start),
        (
            "CODE,\"n\",$8000",
            "[SAVETAP] Syntax error. Missing block length",
        ),
        ("HEADLESS,,2", start),
        (",$8000", "[SAVETAP] Syntax error. No parameters"),
    ] {
        assert_eq!(block(words).err().as_deref(), Some(why), "{words}");
    }
    for words in [
        "CODE,\"n\",$8000,2,,5",
        "CODE,\"n\",$8000,2,1,2,3",
        "HEADLESS,$8000,2,1,1",
        "Code,\"n\",$8000,2",
    ] {
        assert!(block(words).is_err(), "{words}");
    }
    let bare = lowers(" savetap \"o\",CODE,\"n\",$8000,2\n");
    let why = "SAVETAP only allowed in real device emulation mode (See DEVICE)";
    assert_eq!(bare.err().as_deref(), Some(why));
}

#[test]
fn savetap_without_a_kind_saves_the_machine() {
    let file = |device: &str, words: &str| {
        lowers(&format!(" device {device}\n savetap {words}\n")).map(|line| line.file)
    };
    for (words, start) in [
        ("\"o\"", None),
        ("\"o\",$8000", num(0x8000)),
        // A kind's name alone is a label.
        ("\"o\",code", Some(Ir::Sym("code".to_owned()))),
    ] {
        for device in ["zxspectrum48", "zxspectrum128", "zxspectrum1024"] {
            let name = "o".to_owned();
            let start = start.clone();
            assert_eq!(
                file(device, words),
                Ok(Some(FileCommand::TapeMachine { name, start })),
                "{words}"
            );
        }
    }
    for words in ["\"o\",", "\"o\",1 2", "\"o\",1,2", "\"\""] {
        assert!(file("zxspectrum48", words).is_err(), "{words}");
    }
    for device in ["zxspectrumnext", "amstradcpc464", "noslot64k", "none"] {
        assert!(file(device, "\"o\",1").is_err(), "{device}");
    }
}
