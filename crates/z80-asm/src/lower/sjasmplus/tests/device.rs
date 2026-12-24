//! `DEVICE`, `SLOT`, `PAGE` and `INCBIN`, read by the runner and lowered,
//! against what SjASMPlus 1.24.0 did with each measured program.

use super::*;

/// What `program` lowered to, with `p.bin` holding 1 to 5 for `INCBIN` and
/// `h.$c` a Hobeta file of 6, 7 and 8, with a 9 after them:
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
    let mut binaries = |name: &str| match name {
        "p.bin" => Some(vec![1, 2, 3, 4, 5]),
        "h.$c" => Some([&b"NAME    C\0\x80\x03\0\x01\0\0\0"[..], &[6, 7, 8, 9]].concat()),
        _ => None,
    };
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
        (r#" binary "p.bin",1,2"#, "0203"),
        (r#" .insert "p.bin",2"#, "030405"),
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
fn inchob_takes_the_data_of_a_hobeta_file() {
    for (program, bytes) in [
        (" inchob \"h.$c\"", "060708"),
        (" INCHOB \"h.$c\" , 1", "0708"),
        (" inchob \"h.$c\",,2", "0607"),
        (" inchob \"h.$c\",1,1", "07"),
        // A length given may go past the one in the header.
        (" inchob \"h.$c\",0,4", "06070809"),
    ] {
        assert_eq!(made(&format!("{program}\n")), [bytes], "{program}");
    }
    let (_, warnings) = run(" inchob \"h.$c\",3\n").expect("no data is a warning");
    assert_eq!(warnings.len(), 1);
    refuses(" inchob \"h.$c\",0,5\n", "file too short: h.$c");
    refuses(" inchob \"h.$c\",\n", "[INCHOB] Syntax error");
    refuses(
        " inchob \"h.$c\",-1\n",
        "[INCHOB] Negative values are not allowed",
    );
    refuses(" inchob \"h.$c\",1,2,3\n", "Unexpected: ,3");
    refuses(
        " inchob \"p.bin\"\n",
        "[INCHOB] Hobeta file has wrong format: p.bin",
    );
    refuses(" inchob \"none\"\n", "[INCHOB] Error opening file: none");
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
    // `ZxSpectrum48` is no device, unless `DEFDEVICE` makes it one.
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

#[test]
fn a_defined_device_is_named_in_any_case() {
    assert_eq!(
        made(" defdevice Mine, $3000, 9, 5\n device MINE\n db 1\n"),
        ["device Mine 9x12288 in 6", "01"]
    );
    // One built in is found first.
    assert_eq!(
        made(" defdevice zxspectrum48,$2000,8\n device zxspectrum48\n"),
        ["device ZXSPECTRUM48 4x16384 in 4"]
    );
    // An argument left out ends the list, and so does text after a value.
    for rest in ["", ",,2", ",3 junk,2"] {
        let program = format!(" defdevice a,$4000,4{rest}\n device a\n");
        assert_eq!(made(&program), ["device a 4x16384 in 4"], "{rest}");
    }
}

#[test]
fn a_device_defined_wrongly_is_refused() {
    let syntax = "[DEFDEVICE] expected syntax is <deviceid>, <slot_size>, <page_count>\
                  [, <slot_0_initial_page>[, ...]]";
    for operands in ["", "a", "a,", "a,$4000", "a,$4000,4,", "\"a\",$4000,4"] {
        refuses(&format!(" defdevice {operands}\n"), syntax);
    }
    refuses(
        " defdevice a,$ff,4\n",
        "[DEFDEVICE] valid slot_size: 256..64ki, page_count: 1..30000",
    );
    refuses(
        " defdevice a,$4000,4,7\n",
        "[DEFDEVICE] invalid initial page: 7",
    );
    refuses(
        " defdevice a,$4000,4\n defdevice A,$4000,4\n",
        "[DEFDEVICE] device with such ID is already defined: A",
    );
    refuses(" device a\n", "[DEVICE] Invalid parameter: a");
}
