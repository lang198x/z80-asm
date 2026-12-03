//! The words that write files, read by the runner and lowered, against
//! what SjASMPlus 1.24.0 accepted and refused. The files themselves are
//! Asm198x's to write, and its gate compares them.

use asm198x_ir::{ArtifactFormat, NexCommand, TapeKind};

use super::*;

/// The save operations `program` lowered to, as text, or every refusal, a
/// line each.
fn saved(program: &str) -> Result<Vec<String>, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let value = |expr: &Ir| eval(expr).map_or_else(|e| e, |v| v.to_string());
    let (mut made, mut refused) = (Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Numbers) {
        match line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None) {
            Ok(lowered) => {
                for op in lowered.items.into_iter().filter_map(|item| item.op) {
                    made.push(match op {
                        Operation::SaveRaw {
                            name,
                            start,
                            length,
                        } => format!(
                            "bin {name} {} {}",
                            value(&start),
                            length.map_or("-".to_owned(), |l| value(&l))
                        ),
                        Operation::SaveTape {
                            file,
                            kind,
                            name,
                            start,
                            length,
                        } => format!(
                            "tap {file} {} {name} {} {}",
                            if kind == TapeKind::Code {
                                "code"
                            } else {
                                "basic"
                            },
                            value(&start),
                            value(&length)
                        ),
                        Operation::SaveCpr { name, pages } => {
                            format!("cpr {name} {}", value(&pages))
                        }
                        Operation::SymbolMap {
                            name,
                            format,
                            virtual_labels,
                        } => format!(
                            "{} {name} {virtual_labels}",
                            if format == ArtifactFormat::CspectMap {
                                "cspect"
                            } else {
                                "labels"
                            }
                        ),
                        Operation::SaveNex(command) => match command {
                            NexCommand::Open { name, values } => format!(
                                "nex open {name} {}",
                                values.iter().map(value).collect::<Vec<_>>().join(",")
                            ),
                            NexCommand::Core(values) => format!(
                                "nex core {}",
                                values.iter().map(value).collect::<Vec<_>>().join(",")
                            ),
                            NexCommand::Auto(values) => format!(
                                "nex auto {}",
                                values.iter().map(value).collect::<Vec<_>>().join(",")
                            ),
                            NexCommand::Close => "nex close".to_owned(),
                        },
                        _ => continue,
                    });
                }
            }
            Err(diagnostic) => refused.push(diagnostic.message().to_owned()),
        }
    }
    let mut problems: Vec<String> = runner
        .diagnostics()
        .iter()
        .map(|(_, diagnostic)| diagnostic.message().to_owned())
        .collect();
    problems.extend(refused);
    if problems.is_empty() {
        Ok(made)
    } else {
        Err(problems.join("\n"))
    }
}

fn made(program: &str) -> Vec<String> {
    saved(program).unwrap_or_else(|problems| panic!("{program}: {problems}"))
}

fn refuses(program: &str, message: &str) {
    let found = saved(program).expect_err(program);
    assert!(
        found.lines().any(|line| line == message),
        "{program}: {found}"
    );
}

const ZX: &str = " device zxspectrum48\n";

#[test]
fn savebin_takes_a_start_and_any_length() {
    assert_eq!(
        made(&format!(
            "{ZX} savebin \"o.bin\",0,2\n savebin 'p.bin',$8000\n"
        )),
        ["bin o.bin 0 2", "bin p.bin 32768 -"]
    );
    let no = "[SAVEBIN] Syntax error. No parameters";
    refuses(&format!("{ZX} savebin \"o.bin\"\n"), no);
    refuses(&format!("{ZX} savebin \"o.bin\",,2\n"), no);
    refuses(
        &format!("{ZX} savebin \"o.bin\",-1\n"),
        "[SAVEBIN] Values less than 0000h are not allowed",
    );
    refuses(
        &format!("{ZX} savebin \"o.bin\",$10000\n"),
        "[SAVEBIN] Values more than FFFFh are not allowed",
    );
    refuses(
        &format!("{ZX} savebin \"o.bin\",0,-1\n"),
        "[SAVEBIN] Negative values are not allowed",
    );
    refuses(
        " savebin \"o.bin\",0,2\n",
        "SAVEBIN only allowed in real device emulation mode (See DEVICE)",
    );
}

#[test]
fn savetap_writes_a_code_or_basic_block() {
    assert_eq!(
        made(&format!(
            "{ZX} savetap \"o.tap\",CODE,\"x\",$8000,2\n savetap \"b.tap\",basic,\"y\",1,2\n"
        )),
        ["tap o.tap code x 32768 2", "tap b.tap basic y 1 2"]
    );
    // SjASMPlus writes these too; this path does not yet.
    for program in [
        format!("{ZX} savetap \"o.tap\",NUMBERS,\"x\",$8000,2\n"),
        format!("{ZX} savetap \"o.tap\"\n"),
        format!("{ZX} savetap \"o.tap\",CODE,\"x\",$8000,2,$8000\n"),
    ] {
        assert!(saved(&program).is_err(), "{program}");
    }
}

#[test]
fn savecpr_needs_the_amstrad_plus_and_a_size_up_to_32() {
    let plus = " device amstradcpcplus\n";
    assert_eq!(
        made(&format!("{plus} savecpr \"o.cpr\"\n savecpr \"p.cpr\",4\n")),
        ["cpr o.cpr 32", "cpr p.cpr 4"]
    );
    let size = "[SAVECPR] only a size from 1 (16KiB) to 32 (512KiB) is allowed";
    refuses(&format!("{plus} savecpr \"o.cpr\",33\n"), size);
    refuses(&format!("{plus} savecpr \"o.cpr\",0\n"), size);
    refuses(
        &format!("{ZX} savecpr \"o.cpr\"\n"),
        "[SAVECPR] is allowed only in AMSTRADCPCPLUS device mode",
    );
}

#[test]
fn symbol_maps_need_a_device() {
    assert_eq!(
        made(&format!(
            "{ZX} labelslist \"o.lbl\"\n labelslist \"v.lbl\",1\n cspectmap \"o.map\"\n"
        )),
        [
            "labels o.lbl false",
            "labels v.lbl true",
            "cspect o.map false"
        ]
    );
    refuses(
        " labelslist \"o.lbl\"\n",
        "LABELSLIST only allowed in real device emulation mode (See DEVICE)",
    );
    refuses(
        &format!("{ZX} labelslist \"\"\n"),
        "[LABELSLIST] No filename",
    );
}

#[test]
fn savenex_reads_open_core_auto_and_close() {
    let next = " device zxspectrumnext\n";
    assert_eq!(
        made(&format!(
            "{next} savenex open \"out.nex\",$8000,$b000\n savenex core 3,0,0\n savenex auto\n \
             savenex close\n"
        )),
        [
            "nex open out.nex 32768,45056",
            "nex core 3,0,0",
            "nex auto ",
            "nex close"
        ]
    );
    assert!(saved(&format!("{next} savenex core 1,2\n")).is_err());
    assert!(saved(&format!("{next} savenex auto 1,2,3\n")).is_err());
    assert!(saved(&format!("{next} savenex bogus\n")).is_err());
    // Not lowered yet.
    assert!(saved(&format!("{next} savenex cfg 1\n")).is_err());
}

#[test]
fn sldopt_changes_nothing_here() {
    assert_eq!(
        made(" sldopt comment todo\n sldopt swapon\n SLDOPT SWAPOFF\n"),
        Vec::<String>::new()
    );
    refuses(
        " sldopt bogus\n",
        "[SLDOPT] Syntax error in <type> (valid: COMMENT, SWAPON, SWAPOFF): bogus",
    );
    refuses(
        " sldopt Comment x\n",
        "[SLDOPT] Syntax error in <type> (valid: COMMENT, SWAPON, SWAPOFF): Comment x",
    );
}
