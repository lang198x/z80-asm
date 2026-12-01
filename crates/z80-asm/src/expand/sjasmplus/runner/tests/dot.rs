//! The dot repeater. Each case was measured on SjASMPlus 1.24.0; what it
//! assembled is in the comments.

use super::*;

fn assemble_with(text: &str, host: &mut TestHost) -> Run {
    run_files(&[("main.asm", text)], host)
}

#[test]
fn a_dot_repeater_runs_the_rest_of_its_line() {
    // gave 00 00 00 01 01 02 02 02 02.
    assert_eq!(
        lines(" .3 nop\n .(2) db 1\n .2 .2 db 2\n"),
        [
            "nop", "nop", "nop", "db 1", "db 1", "db 2", "db 2", "db 2", "db 2"
        ]
    );
    // An expression in brackets, a hexadecimal count, and no blank after
    // the bracket: 00 00, 00 00 00, 00 00.
    let mut host = TestHost::default();
    host.values.insert("(1+1)".to_owned(), 2);
    host.values.insert("0x3".to_owned(), 3);
    let run = assemble_with(" .(1+1) nop\n .0x3 nop\n .(2)nop\n", &mut host);
    assert_eq!(run.lines.len(), 7);
    assert!(run.lines.iter().all(|line| line == "nop"));
    // Brackets inside the count, and one in a string.
    let mut host = TestHost::default();
    host.values.insert("((1+1))".to_owned(), 2);
    host.values.insert("(\")\"-40)".to_owned(), 1);
    let run = assemble_with(" .((1+1)) nop\n .(\")\"-40) db 1\n", &mut host);
    assert_eq!(run.lines, ["nop", "nop", "db 1"]);
    // A define, substituted first: 00 00 01 01.
    assert_eq!(
        lines(" define X 2\n .X nop\n .(X) db 1\n"),
        ["nop", "nop", "db 1", "db 1"]
    );
    // A macro call: 05 05.
    assert_eq!(
        lines("m MACRO a\n db a\n ENDM\n .2 m 5\n"),
        ["db 5", "db 5"]
    );
    // A DUP: the second time, its line is read into the first's body:
    // 01 01 01 01.
    assert_eq!(
        lines(" .2 DUP 2\n db 1\n EDUP\n EDUP\n"),
        ["db 1", "db 1", "db 1", "db 1"]
    );
    // The rest of the line is substituted again each time.
    assert_eq!(lines(" .3 db __COUNTER__\n"), ["db 0", "db 0", "db 0"]);
}

#[test]
fn a_label_comes_before_a_dot_repeater() {
    // `lbl .2 nop` then `dw lbl`: 00 00 00 00.
    assert_eq!(lines("lbl .2 nop\n"), ["label: lbl .2 nop", "nop", "nop"]);
    // The host has the label before the count is evaluated.
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        "lbl .(1) nop\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    assert!(runner.next_line(&mut host).expect("the label").label_only());
    assert_eq!(host.evaluated, 0);
    assert!(runner.next_line(&mut host).is_some());
    assert_eq!(host.evaluated, 1);
}

#[test]
fn a_dot_repeater_needs_a_count_of_one_or_more() {
    // "Dot-repeater must be followed by number or parentheses" for the
    // first three, ".N must be positive integer" for the fourth; each line
    // did nothing, and 01 followed.
    let needs = "a dot repeater needs a count, as `.3` then a blank, or `.(n)`";
    for (text, problem) in [
        (" .3nop\n db 1\n", needs),
        (" .(2 nop\n db 1\n", needs),
        (" .2\n db 1\n", needs),
        (
            " .0 nop\n db 1\n",
            "a dot repeater's count must be at least 1: 0",
        ),
        (" .(n) nop\n db 1\n", "no value for `(n)`"),
        (" .(1+) nop\n db 1\n", needs),
    ] {
        let run = assemble(text);
        assert_eq!(run.lines, ["db 1"], "{text:?}");
        assert_eq!(run.problems, [problem], "{text:?}");
    }
    // A dot alone or before a letter is no repeater: "Unrecognized
    // instruction", which the host reports.
    assert_eq!(lines(" . nop\n .x nop\n"), [". nop", ".x nop"]);
    // A problem in the label before it is still reported.
    let run = assemble("1x .2 nop\n");
    assert_eq!(run.lines, ["label: 1x .2 nop", "nop", "nop"]);
    assert_eq!(run.problems.len(), 2, "{:?}", run.problems);
}

#[test]
fn a_copy_that_reads_on_reads_the_lines_after_it() {
    // Each copy's IF takes the next block: 00 3E 01 76.
    assert_eq!(
        lines(" .2 IF 1\n nop\n ENDIF\n ld a,1\n ENDIF\n halt\n"),
        ["nop", "ld a,1", "halt"]
    );
    // An ELSE and an ELSEIF belong to the copy whose block they are in: 76,
    // then 76.
    assert_eq!(
        lines(" .2 IF 0\n nop\n ELSE\n halt\n ENDIF\n ld a,1\n ENDIF\n"),
        ["halt"]
    );
    assert_eq!(
        lines(" .2 IF 0\n nop\n ELSEIF 1\n halt\n ENDIF\n ld a,1\n ENDIF\n"),
        ["halt"]
    );
    // Inside another block, which ends after the copies' blocks: 00 76 3E 01.
    assert_eq!(
        lines(" IF 1\n .2 IF 1\n nop\n ENDIF\n halt\n ENDIF\n ENDIF\n ld a,1\n"),
        ["nop", "halt", "ld a,1"]
    );
    // Copies of copies: 01 02 03 04 76.
    assert_eq!(
        lines(
            " .2 .2 IF 1\n db 1\n ENDIF\n db 2\n ENDIF\n db 3\n ENDIF\n db 4\n ENDIF\n \
             halt\n"
        ),
        ["db 1", "db 2", "db 3", "db 4", "halt"]
    );
    // The rest of a line split at colons comes first, and the second copy
    // reads on to the end of the file: 00 76, and "[IF] No ENDIF".
    let run = assemble(" .2 IF 1 : nop : ENDIF\n halt\n");
    assert_eq!(run.lines, ["nop", "halt"]);
    assert_eq!(run.problems, ["this IF has no ENDIF"]);
}

#[test]
fn the_next_copy_waits_for_the_last_copys_block() {
    // The second copy's condition is evaluated only once the first copy's
    // block has ended. The count is evaluated first.
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        " .2 IF 1\n nop\n ENDIF\n halt\n ENDIF\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    assert!(runner.next_line(&mut host).is_some());
    assert_eq!(host.evaluated, 2);
    assert!(runner.next_line(&mut host).is_some());
    assert_eq!(host.evaluated, 3);
    // Copies run before the line after them, inside a block too: 01 01 02.
    assert_eq!(
        lines(" IF 1\n .2 db 1\n db 2\n ENDIF\n"),
        ["db 1", "db 1", "db 2"]
    );
}

#[test]
fn a_copy_reads_on_in_a_repeat_or_macro() {
    // 00 76 00 76 3E 01.
    assert_eq!(
        lines(" DUP 2\n .2 IF 1\n nop\n ENDIF\n halt\n ENDIF\n EDUP\n ld a,1\n"),
        ["nop", "halt", "nop", "halt", "ld a,1"]
    );
    // 00 76 3E 01.
    assert_eq!(
        lines(" MACRO m\n .2 IF 1\n nop\n ENDIF\n halt\n ENDIF\n ENDM\n m\n ld a,1\n"),
        ["nop", "halt", "ld a,1"]
    );
}

#[test]
fn each_copy_left_open_is_refused_and_the_next_still_runs() {
    // "[IF] No ENDIF" twice, and 00.
    let run = assemble(" .3 IF 1\n nop\n ENDIF\n");
    assert_eq!(run.lines, ["nop"]);
    assert_eq!(
        run.problems,
        ["this IF has no ENDIF", "this IF has no ENDIF"]
    );
    // At the end of each pass of a repeat: four times, and 00 00 76.
    let run = assemble(" DUP 2\n .2 IF 1\n nop\n EDUP\n halt\n");
    assert_eq!(run.lines, ["nop", "nop", "halt"]);
    assert_eq!(run.problems, ["this IF has no ENDIF"; 4]);
    // At the end of a macro: twice, and 00 76.
    let run = assemble(" MACRO m\n .2 IF 1\n nop\n ENDM\n m\n halt\n");
    assert_eq!(run.lines, ["nop", "halt"]);
    assert_eq!(
        run.problems,
        ["this IF has no ENDIF", "this IF has no ENDIF"]
    );
    // A Lua block holds the next copy back too: 76.
    let run = assemble(" .2 LUA\n x = 1\n ENDLUA\n nop\n ENDLUA\n halt\n");
    assert_eq!(run.lines, ["halt"]);
    assert_eq!(run.unsupported.len(), 2, "{:?}", run.unsupported);
    // Each copy's Lua block reaches the end of the file: "Unexpected end of
    // lua script" twice, and 01.
    let run = assemble(" db 1\n .2 LUA\n x = 1\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(run.unsupported.len(), 2, "{:?}", run.unsupported);
}

#[test]
fn a_copy_may_define_a_macro_from_the_lines_after_it() {
    // 07.
    assert_eq!(lines(" .1 MACRO m\n db 7\n ENDM\n m\n"), ["db 7"]);
    // The second copy is refused, as `m` is taken, and reads nothing: 76
    // 00, "Duplicate macroname" and "End macro without macro".
    let run = assemble(" .2 MACRO m\n nop\n ENDM\n halt\n ENDM\n m\n");
    assert_eq!(run.lines, ["halt", "nop"]);
    assert_eq!(
        run.problems,
        [
            "the macro `m` is already defined",
            "this ENDM has no MACRO before it"
        ]
    );
    // In a repeat, each copy is refused, and the ENDM ends the repeat: 00
    // 76, and "End repeat without repeat".
    let run = assemble(" DUP 1\n .2 MACRO m\n nop\n ENDM\n EDUP\n halt\n");
    assert_eq!(run.lines, ["nop", "halt"]);
    assert_eq!(
        run.problems,
        [
            "a MACRO cannot be defined inside a macro or repeat",
            "a MACRO cannot be defined inside a macro or repeat",
            "this EDUP has no DUP, REPT or WHILE before it"
        ]
    );
}

#[test]
fn a_copy_never_ends_a_block_around_it() {
    // "ENDIF without IF" twice, and 00 76: the block ends at the ENDIF
    // after it.
    let run = assemble(" IF 1\n .2 ENDIF\n nop\n ENDIF\n halt\n");
    assert_eq!(run.lines, ["nop", "halt"]);
    assert_eq!(
        run.problems,
        [
            "this ENDIF has no IF before it",
            "this ENDIF has no IF before it"
        ]
    );
    // Nor an ELSE: "ELSE without IF", and 00 76.
    let run = assemble(" IF 1\n .1 ELSE\n nop\n ENDIF\n halt\n");
    assert_eq!(run.lines, ["nop", "halt"]);
    assert_eq!(run.problems, ["this ELSE has no IF before it"]);
    // In a repeat, each copy ends the repeat: 00 3E 01.
    let run = assemble(" DUP 2\n nop\n .2 ENDIF\n halt\n EDUP\n ld a,1\n");
    assert_eq!(run.lines, ["nop", "ld a,1"]);
    assert_eq!(run.problems.len(), 4, "{:?}", run.problems);
    // Skipped, its count hides its IF: 76, and "ENDIF without IF".
    let run = assemble(" IF 0\n .2 IF 1\n nop\n ENDIF\n ENDIF\n halt\n");
    assert_eq!(run.lines, ["halt"]);
    assert_eq!(run.problems, ["this ENDIF has no IF before it"]);
}

#[test]
fn a_copy_reads_no_lines_to_close_a_brace() {
    // "closing } missing" for each copy, then "Unrecognized instruction:
    // 1 }", and 02 76.
    let run = assemble(" STRUCT s\na byte 0\n ENDS\n .2 s {\n 1 }\n s { 2 }\n halt\n");
    assert_eq!(
        run.lines,
        [
            "STRUCT s", "a byte 0", "ENDS", "s {", "s {", "1 }", "s { 2 }", "halt"
        ]
    );
}

#[test]
fn copies_still_run_after_end() {
    // 01 02 01 02 01 02: each copy runs the macro, END and all.
    assert_eq!(
        lines(" MACRO m\n db 1\n END\n db 2\n ENDM\n .3 m\n db 3\n"),
        [
            "db 1", "END", "db 2", "db 1", "END", "db 2", "db 1", "END", "db 2"
        ]
    );
    // A copy's IF after END reads nothing, and is not refused: 01.
    assert_eq!(
        lines(" .2 IF 1\n db 1\n END\n ENDIF\n db 2\n"),
        ["db 1", "END"]
    );
    // In a macro, the rest of the body then runs: "ENDIF without IF", and
    // 01 02.
    let run = assemble(" MACRO m\n .2 IF 1\n db 1\n END\n ENDIF\n db 2\n ENDM\n m\n");
    assert_eq!(run.lines, ["db 1", "END", "db 2"]);
    assert_eq!(run.problems, ["this ENDIF has no IF before it"]);
    // Nor does a copy's Lua block: "Unexpected end of lua script" twice,
    // "End of lua script without script", and 04 05.
    let run = assemble(" MACRO m\n END\n .2 LUA\n db 4\n ENDLUA\n db 5\n ENDM\n m\n");
    assert_eq!(run.lines, ["END", "db 4", "ENDLUA", "db 5"]);
    assert_eq!(run.unsupported.len(), 2, "{:?}", run.unsupported);
}

#[test]
fn copies_count_towards_the_repeated_lines() {
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        " .100 nop\n db 1\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    runner.max_repeated = 20;
    let mut count = 0;
    while runner.next_line(&mut host).is_some() {
        count += 1;
    }
    assert!((19..=22).contains(&count), "{count}");
    let unsupported = runner
        .diagnostics()
        .into_iter()
        .filter(|(_, d)| d.kind() == DiagnosticKind::Unsupported)
        .count();
    assert_eq!(unsupported, 1);
}
