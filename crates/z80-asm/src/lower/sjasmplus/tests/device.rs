//! `DEVICE`, `SLOT`, `PAGE` and `INCBIN`, read by the runner and lowered,
//! against what SjASMPlus 1.24.0 did with each measured program.

use super::*;

/// What `program` lowered to, with `p.bin` holding 1 to 5 for `INCBIN`:
/// each operation that wrote bytes or set up the device, as text; the
/// warnings; or every refusal, a line each.
fn run(program: &str) -> Result<(Vec<String>, Vec<String>), String> {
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
    let mut binaries = |name: &str| (name == "p.bin").then(|| vec![1, 2, 3, 4, 5]);
    let (mut made, mut warnings, mut refused) = (Vec::new(), Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Numbers) {
        match line(&active, &profile, Cpu::Z80, &Nothing, &mut binaries) {
            Ok(lowered) => {
                warnings.extend(lowered.warnings());
                for op in lowered.items.into_iter().filter_map(|item| item.op) {
                    made.push(match op {
                        Operation::Device(None) => "device none".to_owned(),
                        Operation::Device(Some(spec)) => format!(
                            "device {} {}x{} in {}",
                            spec.name, spec.pages, spec.slot_size, spec.slots
                        ),
                        Operation::DeviceSlot(slot) => format!("slot {}", eval(&slot)?),
                        Operation::DevicePage(page) => format!("page {}", eval(&page)?),
                        Operation::Bytes(bytes) => bytes
                            .iter()
                            .map(|byte| eval(byte).map(|b| format!("{b:02x}")))
                            .collect::<Result<String, _>>()?,
                        other => crate::lower::encode::encode_at(&other, &|_| None, 0)
                            .ok_or("an operation not built here")?
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect(),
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
        Ok((made, warnings))
    } else {
        Err(problems.join("\n"))
    }
}

fn made(program: &str) -> Vec<String> {
    run(program)
        .unwrap_or_else(|problems| panic!("{program}: {problems}"))
        .0
}

fn refuses(program: &str, message: &str) {
    let found = run(program).expect_err(program);
    assert!(
        found.lines().any(|line| line == message),
        "{program}: {found}"
    );
}

#[test]
fn incbin_takes_an_offset_and_a_length_from_either_end() {
    let cases = [
        (r#" incbin "p.bin""#, "0102030405"),
        (r#" incbin "p.bin",2"#, "030405"),
        (r#" incbin "p.bin",-2"#, "0405"),
        (r#" incbin "p.bin",1,2"#, "0203"),
        (r#" incbin "p.bin",1,-1"#, "020304"),
        (r#" incbin "p.bin",,2"#, "0102"),
        (" incbin <p.bin>", "0102030405"),
        (" incbin 'p.bin'", "0102030405"),
    ];
    for (program, bytes) in cases {
        assert_eq!(made(&format!("{program}\n")), [bytes], "{program}");
    }
    let (made, warnings) = run(" incbin \"p.bin\",5\n").expect("no data is a warning");
    assert_eq!(made, [""]);
    assert_eq!(
        warnings,
        ["include data: requested to include no data (length=0)"]
    );
    refuses(" incbin \"p.bin\",4,2\n", "file too short: p.bin");
    refuses(" incbin \"q.bin\"\n", "opening file: q.bin");
}

#[test]
fn a_device_sets_the_memory_slots_and_pages_map() {
    assert_eq!(made(" device none\n"), ["device none"]);
    assert_eq!(
        made(" device zxspectrum128\n slot $c000\n page 6\n slot 1\n"),
        [
            "device ZXSPECTRUM128 8x16384 in 4",
            "slot 3",
            "page 6",
            "slot 1"
        ]
    );
    assert_eq!(
        made(" DEVICE ZXSPECTRUMNEXT\n SLOT 7\n PAGE 223\n"),
        ["device ZXSPECTRUMNEXT 224x8192 in 8", "slot 7", "page 223"]
    );
    assert_eq!(made(" device zxspectrum48,-1\n").len(), 1);
    refuses(
        " device zxspectrum128\n slot $c001\n",
        "[SLOT] Slot number must be in range 0..3, or exact starting address of slot",
    );
    refuses(
        " device zxspectrum128\n page 8\n",
        "[PAGE] Page number must be in range 0..7: 8",
    );
    refuses(
        " device zxspectrum48,$5000\n",
        "[DEVICE] valid range for RAMTOP is $5D00..$FFFF: 20480",
    );
    // `ZxSpectrum48` is no device: SjASMPlus refuses it, and this path,
    // which does not read `DEFDEVICE` yet, says it cannot tell.
    assert!(run(" device ZxSpectrum48\n").is_err());
}

#[test]
fn slot_and_page_without_a_device_only_warn() {
    let (made, warnings) = run(" slot 1\n page 1\n db 1\n").expect("warnings only");
    assert_eq!(made, ["01"]);
    assert_eq!(
        warnings,
        [
            "SLOT only allowed in real device emulation mode (See DEVICE)",
            "PAGE only allowed in real device emulation mode (See DEVICE)"
        ]
    );
}

#[test]
fn the_next_turns_on_its_instructions_for_good() {
    // Measured: `nextreg 1,2` after `DEVICE ZXSPECTRUMNEXT` is ED 91 01 02,
    // and still is after `DEVICE NONE`.
    assert_eq!(
        made(" device zxspectrumnext\n nextreg 1,2\n device none\n nextreg 1,2\n"),
        [
            "device ZXSPECTRUMNEXT 224x8192 in 8",
            "ed910102",
            "device none",
            "ed910102"
        ]
    );
    assert!(run(" nextreg 1,2\n").is_err());
}

#[test]
fn what_sjasmplus_refuses_in_these_lines_is_refused() {
    // Measured: a name without quotes runs to the next blank, so
    // `p.bin,1` is the whole name.
    refuses(" incbin p.bin,1\n", "opening file: p.bin,1");
    refuses(" incbin \"p.bin\n", "No closing delimiter: \"");
    for program in [
        " incbin \"p.bin\",1,2,3\n",
        " incbin \"p.bin\",nope\n",
        " device\n",
        " device zxspectrum48,$8000,1\n",
        " device zxspectrum48\n slot\n",
        " device zxspectrum48\n page\n",
    ] {
        assert!(run(program).is_err(), "{program}");
    }
}
