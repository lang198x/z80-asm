//! The words that choose where bytes go, against what SjASMPlus 1.24.0
//! accepted and refused. The files are Asm198x's to write.

use super::opt::refuses;
use super::*;
use crate::lower::{FileCommand, Warning};

/// What each line of `program` does with a file, as text, and its warnings.
fn commands(program: &str) -> (Vec<String>, Vec<Warning>) {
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
    let value = |expr: &Ir| eval(expr).map_or_else(|e| e, |v| v.to_string());
    let (mut made, mut warned) = (Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
            .unwrap_or_else(|problem| panic!("{program}: {}", problem.message()));
        warned.extend(lowered.warned);
        made.extend(lowered.file.map(|command| match command {
            FileCommand::Open { name, mode } => format!("{name:?} {mode:?}"),
            FileCommand::Close => "close".to_owned(),
            FileCommand::Size(size) => format!("size {}", value(&size)),
            FileCommand::Seek { to, relative } => format!("seek {} {relative}", value(&to)),
            FileCommand::OpenTape { name, flag } => format!("tape {name} {}", value(&flag)),
            FileCommand::CloseTape => "end tape".to_owned(),
            FileCommand::OpenHex { name } => format!("hex {name}"),
            FileCommand::CloseHex { start } => {
                format!("end hex {:?}", start.as_ref().map(value))
            }
            FileCommand::Export { name, value: at } => format!("export {name} {}", value(&at)),
            FileCommand::Pages { name, .. }
            | FileCommand::CpcSnapshot { name, .. }
            | FileCommand::Plus3Dos { name, .. }
            | FileCommand::Amsdos { name, .. }
            | FileCommand::Snapshot { name, .. }
            | FileCommand::EmptyTrDos { name, .. }
            | FileCommand::Hobeta { name, .. }
            | FileCommand::EmptyTap { name }
            | FileCommand::Tap { name, .. }
            | FileCommand::TrDos { disk: name, .. }
            | FileCommand::Breakpoints { name, .. }
            | FileCommand::TapeMachine { name, .. }
            | FileCommand::CpcTape { name, .. } => format!("saved {name}"),
            FileCommand::Breakpoint { address, .. } => format!("stop {}", value(&address)),
            FileCommand::Nex(_) => "nex".to_owned(),
        }));
    }
    (made, warned)
}

#[test]
fn output_names_a_file_and_how_to_open_it() {
    let program = " output \"a\"\n output <b>,t\n .output c.bin\n OUTPUT 'd' , A\n\
                   \x20output \"e\",r ; why\n output\nx: outend\n";
    assert_eq!(
        commands(program).0,
        [
            r#"Some("a") Truncate"#,
            r#"Some("b") Truncate"#,
            r#"Some("c.bin") Truncate"#,
            r#"Some("d") Append"#,
            r#"Some("e") Rewind"#,
            "None Truncate",
            "close",
        ]
    );
    let mode = "[OUTPUT] Invalid <mode> (valid modes: t, a, r)";
    refuses(" output \"a\",x\n", mode);
    refuses(" output \"a\",\n", mode);
    refuses(" output \"a\" junk\n", "Unexpected: junk");
    refuses(" output \"a\",TT\n", "Unexpected: T");
}

#[test]
fn size_and_fpos_take_a_value_and_a_sign_makes_it_relative() {
    assert_eq!(
        commands(" size 4*2\n size -1\n fpos 1\n fpos -1\n fpos +2\n").0,
        [
            "size 8",
            "size -1",
            "seek 1 false",
            "seek -1 true",
            "seek 2 true"
        ]
    );
    refuses(" size\n", "[SIZE] Syntax error in <filesize>");
    refuses(" fpos\n", "[FPOS] Syntax error");
}

#[test]
fn tapout_takes_a_flag_byte() {
    assert_eq!(
        commands(" tapout \"t\"\n tapend\n tapout \"t\",0\n").0,
        ["tape t 255", "end tape", "tape t 0"]
    );
    refuses(" tapout \"t\",\n", "[TAPOUT] Missing flagbyte value");
}

#[test]
fn a_backslash_in_a_name_becomes_a_slash_with_a_warning() {
    let (made, warned) = commands(" output \"sub\\a\"\n");
    assert_eq!(made, [r#"Some("sub/a") Truncate"#]);
    assert_eq!(warned.len(), 1);
}

#[test]
fn hexout_and_hexend_open_and_close_an_intel_hex_file() {
    let program =
        " hexout \"a\"\n hexend\n HEXOUT b.hex ; why\n hexend $1234\n hexout 'c'\n .hexend -1\n";
    assert_eq!(
        commands(program).0,
        [
            "hex a",
            "end hex None",
            "hex b.hex",
            r#"end hex Some("4660")"#,
            "hex c",
            r#"end hex Some("-1")"#,
        ]
    );
    refuses(" hexout\n", "[HEXOUT] invalid filename");
    refuses(" hexout \"a\",1\n", "Unexpected: ,1");
    refuses(" hexend 1,2\n", "Unexpected: ,2");
}

#[test]
fn export_takes_one_name() {
    refuses(" export\n", "[EXPORT] Syntax error: ");
    refuses(" export 5\n", "[EXPORT] Syntax error: 5");
    refuses(" export @x\n", "[EXPORT] Syntax error: @x");
    refuses(" export x,y\n", "Unexpected: ,y");
}
