//! `SAVEDEV`, `SAVE3DOS` and `SAVEAMSDOS`, against what SjASMPlus 1.24.0 accepted and
//! refused. The files themselves are Asm198x's to write.

use super::snapshot::lowers;
use super::*;
use crate::lower::FileCommand;

fn asks(line: &str) -> FileCommand {
    match lowers(&format!(" device zxspectrum128\n{line}\n")).map(|line| line.file) {
        Ok(Some(command)) => command,
        Ok(None) => panic!("{line}: no file"),
        Err(message) => panic!("{line}: {message}"),
    }
}

#[test]
fn savedev_names_a_file_and_a_span_of_pages() {
    assert_eq!(
        asks(" savedev \"o\", 3, $4000, 5"),
        FileCommand::Pages {
            name: "o".to_owned(),
            page: Ir::Num(3),
            offset: Ir::Num(0x4000),
            length: Ir::Num(5),
        }
    );
}

#[test]
fn save3dos_takes_up_to_three_header_fields() {
    let given = |line: &str| match asks(line) {
        FileCommand::Plus3Dos {
            name,
            start: Ir::Num(0x8000),
            length: Ir::Num(3),
            file_type,
            param1,
            param2,
        } => {
            assert_eq!(name, "o");
            [file_type, param1, param2]
        }
        other => panic!("{line}: {other:?}"),
    };
    let num = |value| Some(Ir::Num(value));
    assert_eq!(given(" save3dos \"o\",$8000,3"), [None, None, None]);
    assert_eq!(given(" save3dos \"o\",$8000,3,0"), [num(0), None, None]);
    assert_eq!(
        given(" save3dos \"o\",$8000,3,0,10,2"),
        [num(0), num(10), num(2)]
    );
}

#[test]
fn saveamsdos_takes_a_start_address_and_a_type() {
    let asked = |entry, file_type| FileCommand::Amsdos {
        name: "o".to_owned(),
        start: Ir::Num(0x8000),
        length: Ir::Num(3),
        entry,
        file_type,
    };
    let num = |value| Some(Ir::Num(value));
    assert_eq!(asks(" saveamsdos \"o\",$8000,3"), asked(None, None));
    assert_eq!(asks(" saveamsdos \"o\",$8000,3,1"), asked(num(1), None));
    assert_eq!(asks(" saveamsdos \"o\",$8000,3,1,0"), asked(num(1), num(0)));
}

#[test]
fn a_backslash_in_the_name_is_turned_with_a_warning() {
    for word in ["savedev \"b\\o\",2,0,1", "save3dos \"b\\o\",$8000,1"] {
        let line = lowers(&format!(" device zxspectrum48\n {word}\n")).expect("a file");
        assert!(matches!(
            line.file,
            Some(FileCommand::Pages { name, .. } | FileCommand::Plus3Dos { name, .. })
                if name == "b/o"
        ));
        assert_eq!(line.warned[0].id(), Some("backslash"));
    }
}

#[test]
fn saves_sjasmplus_refuses_are_refused() {
    let dev = "Expected syntax SAVEDEV <filename>,<startPage>,<startOffset>,<length>";
    let dos = "[SAVE3DOS] expected syntax is \
               <filename>,<address>,<size>[,<type>[,<w2_line>[,<w3>]]]";
    let ams = "[SAVEAMSDOS] expected syntax is \
               <filename>,<address>,<size>[,<start = 0>[,<type = 2>]";
    for (line, message) in [
        ("saveamsdos \"o\",$8000", ams),
        ("saveamsdos \"o\",$8000,3,", ams),
        ("saveamsdos \"o\",$8000,3,1,2,3", ams),
        ("saveamsdos \"o\",$8000,3,,1", "Unexpected: ,,1"),
        ("savedev \"o\"", dev),
        ("savedev \"o\",2,0", dev),
        ("savedev \"o\",2,,1", dev),
        ("savedev \"o\",2,0,1,1", "Unexpected: ,1"),
        ("save3dos \"o\"", dos),
        ("save3dos \"o\",$8000", dos),
        ("save3dos \"o\",$8000,1,", dos),
        ("save3dos \"o\",$8000,1,3,1,2,3", dos),
        ("save3dos \"o\",$8000,1,,5", "Unexpected: ,,5"),
        ("save3dos \"o\",$8000,1,3,,7", "Unexpected: ,,7"),
    ] {
        let program = format!(" device zxspectrum128\n {line}\n");
        assert_eq!(lowers(&program).err().as_deref(), Some(message), "{line}");
    }
    for (line, message) in [
        (
            "savedev \"o\",2,0,1",
            "SAVEDEV only allowed in real device emulation mode (See DEVICE)",
        ),
        (
            "save3dos \"o\",$8000,1",
            "SAVE3DOS works in real device emulation mode (See DEVICE)",
        ),
        (
            "saveamsdos \"o\",$8000,1",
            "SAVEAMSDOS works in real device emulation mode (See DEVICE)",
        ),
    ] {
        let program = format!(" {line}\n");
        assert_eq!(lowers(&program).err().as_deref(), Some(message), "{line}");
    }
}
