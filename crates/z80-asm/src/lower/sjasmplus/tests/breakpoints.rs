//! `BPLIST` and `SETBREAKPOINT`, against what SjASMPlus 1.24.0 accepted and
//! refused. The files themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::{BreakpointFormat, FileCommand};

#[test]
fn bplist_takes_a_name_and_a_format() {
    let list = |words: &str| lowers(&format!(" device zxspectrum48\n bplist {words}\n"));
    for (words, format, warnings) in [
        ("\"o\"", BreakpointFormat::Unreal, 0),
        ("o UNREAL", BreakpointFormat::Unreal, 0),
        ("<o> zesarux", BreakpointFormat::Zesarux, 0),
        ("\"o\" mame and more", BreakpointFormat::Mame, 0),
        ("\"o\"fuse", BreakpointFormat::Fuse, 0),
        ("\"o\", mame", BreakpointFormat::Unreal, 1),
        ("\"o\" Mame", BreakpointFormat::Unreal, 1),
    ] {
        let lowered = list(words).unwrap_or_else(|why| panic!("{words}: {why}"));
        let name = "o".to_owned();
        assert_eq!(
            lowered.file,
            Some(FileCommand::Breakpoints { name, format }),
            "{words}"
        );
        assert_eq!(lowered.warned.len(), warnings, "{words}");
    }
    assert!(list("\"\"").is_err());
    assert!(lowers(" bplist \"o\"\n").is_err());
}

#[test]
fn setbp_takes_an_address_and_a_condition() {
    for (words, address, condition) in [
        ("", Ir::Pc, None),
        ("$1234", Ir::Num(0x1234), None),
        ("1,", Ir::Num(1), None),
        ("1,\"\"", Ir::Num(1), None),
        ("1, 'a=\"b\"'", Ir::Num(1), Some("a=\"b\"")),
        ("1,<a,b>", Ir::Num(1), Some("a,b")),
        ("\"a=1\"", Ir::Pc, Some("a=1")),
    ] {
        for word in ["setbp", "setbreakpoint"] {
            let lowered = lowers(&format!(" {word} {words}\n"));
            let condition = condition.map(str::to_owned);
            let address = address.clone();
            assert_eq!(
                lowered.unwrap_or_else(|why| panic!("{words}: {why}")).file,
                Some(FileCommand::Breakpoint { address, condition }),
                "{words}"
            );
        }
    }
    for words in ["1 2", "1,5", "\"a\" x", "1,\"a\\\"b\""] {
        assert!(lowers(&format!(" setbp {words}\n")).is_err(), "{words}");
    }
}
