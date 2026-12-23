//! The warnings the runner gives, against what SjASMPlus 1.24.0 printed
//! for each measured program.

use super::*;

fn warned(text: &str) -> Vec<String> {
    let run = assemble(text);
    assert!(run.problems.is_empty(), "{text:?}: {:?}", run.problems);
    run.warnings
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn opt_pop_with_nothing_pushed_and_push_after_reset() {
    assert_eq!(
        warned(" opt pop\n nop\n"),
        ["[OPT] no previous syntax found"]
    );
    assert_eq!(
        warned(" opt reset push\n nop\n"),
        ["[OPT] pushing syntax status after reset"]
    );
    assert_eq!(warned(" opt push\n opt pop\n opt push reset\n"), none());
}

#[test]
fn undefine_of_a_name_no_define_made() {
    assert_eq!(
        warned(" undefine foo ; x\n"),
        ["[UNDEFINE] Identifier not found: foo"]
    );
    assert_eq!(warned(" define foo 1\n undefine foo\n"), none());
}

#[test]
fn endm_ending_a_repeat() {
    let endm = "ENDM used as DUP/REPT block terminator, this is deprecated (and bugged when \
                used inside macro), change to EDUP or ENDR";
    assert_eq!(warned(" dup 2\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" rept 2\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" while 0\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" dup 2\n nop\n edup\n"), none());
    // The outer body's read passes the inner `ENDM`, and each run of the
    // inner repeat reads its body again: 1 + 3, and 2 + 2 * 3.
    assert_eq!(warned(" dup 3\n dup 1\n nop\n endm\n edup\n").len(), 4);
    assert_eq!(
        warned(" dup 2\n dup 1\n dup 1\n nop\n endm\n endm\n edup\n").len(),
        8
    );
    assert_eq!(warned(" dup 0\n nop\n endm\n"), [endm]);
}

#[test]
fn a_module_left_open_when_the_source_ends() {
    assert_eq!(
        warned(" module foo\n nop\n"),
        ["ENDMODULE missing for module: foo"]
    );
    assert_eq!(
        warned(" module a\n module b\n nop\n"),
        ["ENDMODULE missing for module: a.b"]
    );
    assert_eq!(
        warned(" module a\n module b\n nop\n endmodule\n"),
        ["ENDMODULE missing for module: a"]
    );
    assert_eq!(warned(" module a\n nop\n endmodule\n"), none());
}

#[test]
fn an_empty_macro_argument_or_array_item() {
    let empty = |rest: &str| {
        format!("[Macro argument parser] empty value: {rest}")
            .trim_end()
            .to_owned()
    };
    let mm = " macro mm a,b\n db 1\n endm\n";
    assert_eq!(warned(&format!("{mm} mm 1,\n")), [empty("")]);
    assert_eq!(warned(&format!("{mm} mm 1, ; c\n")), [empty("")]);
    assert_eq!(warned(&format!("{mm} mm <>,1\n")), [empty("<>,1")]);
    assert_eq!(warned(&format!("{mm} mm , 2 ; c\n")), [empty(", 2")]);
    assert_eq!(warned(&format!("{mm} mm 1,2\n")), none());
    assert_eq!(warned(" macro mm a\n db 1\n endm\n mm\n"), [empty("")]);
    assert_eq!(
        warned(" defarray arr 1,,2\n defarray+ arr ,3\n"),
        [empty(",2"), empty(",3")]
    );
}

#[test]
fn a_backslash_in_an_include_name() {
    let run = run_files(
        &[
            ("main.asm", " include \"sub\\inc.asm\"\n"),
            ("sub/inc.asm", " nop\n"),
        ],
        &mut TestHost::default(),
    );
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(run.lines, ["nop"]);
    assert_eq!(
        run.warnings,
        [
            "File name contains \\, use / instead (\\ fails on most of the supported platforms): \
          sub\\inc.asm"
        ]
    );
}

#[test]
fn a_default_too_wide_where_a_structure_is_defined() {
    assert_eq!(
        warned(
            " struct s\na byte 300\nb block 2,300\nc word 70000\nd d24 16777216\ne dword -1\n ends\n"
        ),
        [
            "value 0x12C is truncated to 8bit value: 0x2C",
            "value 0x12C is truncated to 8bit value: 0x2C",
            "value 0x11170 is truncated to 16bit value: 0x1170",
            "value 0x1000000 is truncated to 24bit value: 0x000000",
        ]
    );
}

/// The warnings `text` gives where `later` has no value yet, worth 1.
fn warned_forward(text: &str) -> Vec<String> {
    let mut host = TestHost::default();
    host.forward.insert("later".to_owned(), 1);
    host.forward.insert("later + 1".to_owned(), 2);
    let run = run_files(&[("main.asm", text)], &mut host);
    assert!(run.problems.is_empty(), "{text:?}: {:?}", run.problems);
    run.warnings
}

#[test]
fn a_condition_using_a_label_with_no_value_yet() {
    let forward = |rest: &str| format!("forward reference of symbol: {rest}");
    // Measured: `IF` and `IFN` quote from the keyword, a dot included;
    // `ELSEIF` from the character after it; `WHILE` its condition from
    // straight after the keyword.
    assert_eq!(
        warned_forward(" if   later\n endif\n"),
        [forward("if   later")]
    );
    assert_eq!(
        warned_forward("lab if later\n endif\n"),
        [forward("if later")]
    );
    assert_eq!(
        warned_forward(" .ifn later\n endif\n"),
        [forward(".ifn later")]
    );
    assert_eq!(
        warned_forward(" if 0\n elseif   later + 1\n endif\n"),
        [forward("  later + 1")]
    );
    assert_eq!(
        warned_forward(" while   later\n nop\n endw\n"),
        [forward("   later")]
    );
    assert_eq!(
        warned_forward(" while later, 5\n nop\n endw\n"),
        [forward(" later")]
    );
    // `-ok` silences it, and a label with a value gives none.
    assert_eq!(warned_forward(" if later ; fwdref-ok\n endif\n"), none());
    assert_eq!(warned_forward(" if 1\n endif\n"), none());
}

#[test]
fn an_assemblers_own_warnings_read_the_lines_comment() {
    // Measured wording: `org $9000` after a byte at $8000 skipped 4095, and
    // a label at 1 in pass 3 that was 0 in pass 2.
    let org = Warning::FileOrg(4095);
    assert_eq!(
        org.message(),
        "ORG does not pad output file to reach target address, bytes skipped: 4095"
    );
    assert_eq!(
        Warning::LabelChanged {
            previous: 0,
            now: -1
        }
        .message(),
        "Label has different value in pass 3: previous value 0 not equal 4294967295"
    );
    let silences = |text: &str| {
        let mut runner = Runner::new(
            "main.asm",
            text,
            Vec::new(),
            |_: &str| None,
            Profile::SJASMPLUS_1_24_0,
            predefined(3, 0, 0),
        )
        .expect("a SjASMPlus profile");
        let line = runner
            .next_line(&mut TestHost::default())
            .expect("one line");
        line.silences(&org)
    };
    assert!(silences(" org 5 ; fileorg-ok\n"));
    assert!(!silences(" org 5 ; fileorg\n"));
    assert!(!silences(" org 5\n"));
}

#[test]
fn sldopt_swaps_left_unpaired_in_a_macro_or_an_include() {
    let unpaired =
        |name: &str| format!("SLDOPT swapon/swapoff unevenly paired within macro/include: {name}");
    let run = run_files(
        &[
            (
                "main.asm",
                " include \"inc.asm\"\n nop\n macro mm\n sldopt swapoff\n endm\n mm\n \
                 sldopt swapon\n sldopt swapoff\n nop\n",
            ),
            ("inc.asm", " sldopt swapon\n nop\n"),
        ],
        &mut TestHost::default(),
    );
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(run.warnings, [unpaired("inc.asm"), unpaired("mm")]);
    // The root file is never warned of, nor a balanced macro.
    assert_eq!(warned(" sldopt swapon\n nop\n"), none());
    assert_eq!(
        warned(" macro mm\n sldopt swapon\n sldopt swapoff\n endm\n mm\n"),
        none()
    );
}

/// The warnings the last of two passes over `text` gives, the device a
/// lone `DEVICE` set carried from the first, as SjASMPlus carries it.
fn warned_second_pass(text: &str) -> Vec<String> {
    let pass = |global: Option<crate::expand::sjasmplus::GlobalDevice>| {
        let mut runner = Runner::new(
            "main.asm",
            text,
            Vec::new(),
            |_: &str| None,
            Profile::SJASMPLUS_1_24_0,
            predefined(3, 0, 0),
        )
        .expect("a SjASMPlus profile");
        if let Some(global) = global {
            runner.set_global_device(global);
        }
        let mut host = TestHost::default();
        while runner.next_line(&mut host).is_some() {}
        let warnings: Vec<String> = runner
            .take_warnings()
            .into_iter()
            .map(|(_, warning)| warning.message())
            .collect();
        (runner.global_device(), warnings)
    };
    let (global, _) = pass(None);
    pass(global).1
}

#[test]
fn a_ramtop_a_device_ignores_or_a_device_reopened_with_another() {
    // Measured: each as SjASMPlus's last pass gives it.
    let ignored = "current device doesn't init memory in any way (RAMTOP is ignored)";
    let reopened = "[DEVICE] this device was already opened with different RAMTOP value";
    assert_eq!(
        warned_second_pass(" device zxspectrumnext, 32768\n nop\n"),
        none()
    );
    assert_eq!(
        warned_second_pass(" device zxspectrum48\n device zxspectrumnext, 32768\n nop\n"),
        [ignored]
    );
    assert_eq!(
        warned_second_pass(
            " device zxspectrumnext, 32768\n device zxspectrum48\n device zxspectrumnext, 32768\n"
        ),
        [ignored, ignored]
    );
    assert_eq!(
        warned_second_pass(" DEVICE ZXSPECTRUM48, 32768\n DEVICE ZXSPECTRUM48, 36864\n"),
        [reopened]
    );
    // A name written in small letters never finds the device made before.
    assert_eq!(
        warned_second_pass(" device zxspectrum48, 32768\n device zxspectrum48, 36864\n"),
        none()
    );
    assert_eq!(
        warned_second_pass(
            " DEVICE ZXSPECTRUM48, 32768\n DEVICE ZXSPECTRUM128\n DEVICE ZXSPECTRUM48, 36864\n"
        ),
        [reopened]
    );
    assert_eq!(
        warned_second_pass(" DEVICE ZXSPECTRUM48\n DEVICE ZXSPECTRUM48, 36864\n"),
        [reopened]
    );
}

#[test]
fn opt_w_makes_the_lines_after_it_treat_warnings_as_errors() {
    // Measured: under `--syntax=w` each warning is an error with its text;
    // `OPT reset` turns it off again, and a line before it is unaffected.
    let flags = |text: &str| {
        let mut runner = Runner::new(
            "main.asm",
            text,
            Vec::new(),
            |_: &str| None,
            Profile::SJASMPLUS_1_24_0,
            predefined(3, 0, 0),
        )
        .expect("a SjASMPlus profile");
        let mut host = TestHost::default();
        let mut flags = Vec::new();
        while let Some(line) = runner.next_line(&mut host) {
            flags.push(line.warnings_are_errors());
        }
        (flags, runner.warnings_are_errors())
    };
    assert_eq!(
        flags(" nop\n opt --syntax=abfw\n nop\n"),
        (vec![false, true], true)
    );
    assert_eq!(
        flags(" opt --syntax=w\n nop\n opt reset\n nop\n"),
        (vec![true, false], false)
    );
}

/// The number and RAMTOP of the device open after each line of `text`.
fn opened(text: &str) -> Vec<Option<(usize, i64)>> {
    let mut runner = Runner::new(
        "main.asm",
        text,
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let mut host = TestHost::default();
    let mut opened = Vec::new();
    while runner.next_line(&mut host).is_some() {
        let open = runner.open_device();
        opened.push(open.map(|open| (open.number, open.ramtop)));
    }
    opened
}

#[test]
fn a_device_named_in_capitals_is_opened_again_and_in_small_letters_is_new() {
    let (first, second) = (Some((0, 0x5D5B)), Some((1, 0x5D5B)));
    assert_eq!(
        opened(" nop\n DEVICE ZXSPECTRUM48\n DEVICE NONE\n DEVICE ZXSPECTRUM48\n"),
        [None, first, None, first]
    );
    assert_eq!(
        opened(" device zxspectrum48\n device zxspectrum48\n DEVICE ZXSPECTRUM48\n"),
        [first, second, second]
    );
    // One in capitals is the first made of its name, if none is open.
    assert_eq!(
        opened(" device zxspectrum48 : device zxspectrum48 : device none : DEVICE ZXSPECTRUM48\n"),
        [first, second, None, first]
    );
    assert_eq!(
        opened(" device zxspectrum48,-1\n device zxspectrumnext\n"),
        [Some((0, -1)), Some((1, 0))]
    );
}
