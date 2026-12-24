//! `SAVESNA` and `SAVECPCSNA`, against what SjASMPlus 1.24.0 accepted and refused. The
//! snapshot itself is Asm198x's to write.

use super::*;
use crate::lower::{FileCommand, Lowered, Warning};

/// What the last line of `program` lowers to, or the first refusal.
pub(super) fn lowers(program: &str) -> Result<Lowered, String> {
    lowers_with(program, &mut |_| None)
}

/// As [`lowers`], with `binaries` for the files the program reads.
pub(super) fn lowers_with(
    program: &str,
    binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Lowered, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let mut lowered = None;
    while let Some(active) = runner.next_line(&mut Numbers) {
        let line = line(&active, &profile, Cpu::Z80, &Nothing, binaries);
        lowered = Some(line.map_err(|problem| problem.message().to_owned())?);
    }
    Ok(lowered.expect("a line"))
}

/// The file and the start address `line` asks for on `device`.
fn asks(device: &str, line: &str) -> (String, Option<Ir>) {
    match lowers(&format!(" device {device}\n{line}\n")).map(|line| line.file) {
        Ok(Some(FileCommand::Snapshot { name, start })) => (name, start),
        Ok(_) => panic!("{line}: no snapshot"),
        Err(message) => panic!("{line}: {message}"),
    }
}

#[test]
fn savesna_names_a_file_and_a_start() {
    for device in ["zxspectrum48", "zxspectrum128", "zxspectrum1024"] {
        assert_eq!(
            asks(device, " savesna \"a.sna\",$8000"),
            ("a.sna".to_owned(), Some(Ir::Num(0x8000)))
        );
    }
    let (name, start) = asks("zxspectrum48", " savesna \"a.sna\"");
    assert_eq!((name.as_str(), start), ("a.sna", None));
}

#[test]
fn a_backslash_in_the_name_is_turned_with_a_warning() {
    let line = lowers(" device zxspectrum48\n savesna \"b\\a.sna\",$8000\n").expect("a snapshot");
    assert!(matches!(line.file, Some(FileCommand::Snapshot { name, .. }) if name == "b/a.sna"));
    assert_eq!(line.warned.len(), 1);
    assert_eq!(line.warned[0].id(), Some("backslash"));
}

#[test]
fn snapshots_sjasmplus_refuses_are_refused() {
    let device = "[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128.";
    for (program, message) in [
        (
            " savesna \"a.sna\",$8000\n",
            "SAVESNA only allowed in real device emulation mode (See DEVICE)",
        ),
        (" device zxspectrumnext\n savesna \"a.sna\",$8000\n", device),
        (" device noslot64k\n savesna \"a.sna\",$8000\n", device),
        (
            " device zxspectrum48\n savesna \"a.sna\",-1\n",
            "[SAVESNA] Negative values are not allowed",
        ),
        (
            " device zxspectrum48\n savesna \"a.sna\",$8000,1\n",
            "Unexpected: ,1",
        ),
    ] {
        assert_eq!(lowers(program).err().as_deref(), Some(message), "{program}");
    }
}

/// SjASMPlus writes no file here and says nothing.
#[test]
fn a_comma_with_no_start_after_it_is_refused() {
    let refused = lowers(" device zxspectrum48\n savesna \"a.sna\",\n").err();
    assert_eq!(refused.as_deref(), Some("[SAVESNA] Missing start address"));
}

#[test]
fn the_warnings_are_worded_as_sjasmplus_words_them() {
    let partial = Warning::SnapshotPartial("a.sna".to_owned());
    assert_eq!(partial.id(), Some("sna128"));
    assert_eq!(
        partial.message(),
        "only 128kb will be written to snapshot: a.sna"
    );
    assert_eq!(Warning::SnapshotOverwrites.id(), Some("sna48"));
    assert_eq!(Warning::SnapshotStart.id(), None);
}

#[test]
fn savecpcsna_names_a_file_and_a_start() {
    for device in ["amstradcpc464", "amstradcpc6128"] {
        for (operands, expected) in [("", None), (",$8000", Some(Ir::Num(0x8000)))] {
            let program = format!(" device {device}\n savecpcsna \"a.sna\"{operands}\n");
            assert_eq!(
                lowers(&program).expect("a snapshot").file,
                Some(FileCommand::CpcSnapshot {
                    name: "a.sna".to_owned(),
                    start: expected,
                })
            );
        }
    }
}

#[test]
fn cpc_snapshots_sjasmplus_refuses_are_refused() {
    let device = "[SAVECPCSNA] Device must be AMSTRADCPC464 or AMSTRADCPC6128.";
    for (program, message) in [
        (
            " savecpcsna \"a\",0\n",
            "SAVECPCSNA only allowed in real device emulation mode (See DEVICE)",
        ),
        (" device zxspectrum48\n savecpcsna \"a\",0\n", device),
        (" device amstradcpcplus\n savecpcsna \"a\",0\n", device),
        (
            " device amstradcpc464\n savecpcsna \"a\",-1\n",
            "[SAVECPCSNA] Negative values are not allowed",
        ),
        (
            " device amstradcpc464\n savecpcsna \"a\",0,1\n",
            "Unexpected: ,1",
        ),
        // SjASMPlus writes no file here and says nothing.
        (
            " device amstradcpc464\n savecpcsna \"a\",\n",
            "[SAVECPCSNA] Missing start address",
        ),
    ] {
        assert_eq!(lowers(program).err().as_deref(), Some(message), "{program}");
    }
}
