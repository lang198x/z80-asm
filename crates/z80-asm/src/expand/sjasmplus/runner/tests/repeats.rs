//! `DUP`, `REPT` and `WHILE`. Each case was measured on SjASMPlus 1.24.0;
//! what it assembled is in the comments.

use super::*;

fn host_with(set: impl FnOnce(&mut TestHost)) -> TestHost {
    let mut host = TestHost::default();
    set(&mut host);
    host
}

fn assemble_with(text: &str, host: &mut TestHost) -> Run {
    run_files(&[("main.asm", text)], host)
}

#[test]
fn each_word_runs_its_body_again() {
    // gave 00 00 00 01 01 02 02.
    assert_eq!(
        lines(" DUP 3\n nop\n EDUP\n REPT 2\n db 1\n ENDR\n .dup 2\n db 2\n .edup\n"),
        ["nop", "nop", "nop", "db 1", "db 1", "db 2", "db 2"]
    );
    // `WHILE` ends with `ENDW`, and any end word ends any repeat.
    let mut host = host_with(|host| {
        host.turns.insert("go".to_owned(), [1, 1, 0].into());
    });
    let run = assemble_with(" WHILE go\n db 1\n EDUP\n DUP 1\n db 2\n ENDW\n", &mut host);
    assert_eq!(run.lines, ["db 1", "db 1", "db 2"]);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
}

#[test]
fn a_count_is_zero_or_more() {
    // `DUP 0` ran nothing. `DUP -1` gave "Repeat value must be positive or
    // zero", ran its body once as ordinary lines, and its EDUP had no
    // repeat: 02 03.
    let run = assemble(" DUP 0\n db 1\n EDUP\n DUP -1\n db 2\n EDUP\n db 3\n");
    assert_eq!(run.lines, ["db 2", "db 3"]);
    assert_eq!(
        run.problems,
        [
            "a DUP count cannot be negative: -1",
            "this EDUP has no DUP, REPT or WHILE before it"
        ]
    );
    // The count is a 32-bit int, so 2^32 + 1 runs once, and 2^31 is
    // negative.
    let mut host = TestHost::default();
    host.values.insert("big".to_owned(), (1 << 32) + 1);
    host.values.insert("half".to_owned(), 1 << 31);
    let run = assemble_with(" DUP big\n nop\n EDUP\n DUP half\n EDUP\n", &mut host);
    assert_eq!(run.lines, ["nop"]);
    assert_eq!(
        run.problems,
        [
            "a DUP count cannot be negative: -2147483648",
            "this EDUP has no DUP, REPT or WHILE before it"
        ]
    );
    // A count in brackets is still a count: 01 01.
    assert_eq!(lines(" DUP (2)\n db 1\n EDUP\n"), ["db 1", "db 1"]);
    // A count that is no expression starts no repeat.
    let run = assemble(" REPT\n nop\n ENDR\n");
    assert_eq!(run.lines, ["nop"]);
    assert_eq!(
        run.problems,
        [
            "this count is not an expression",
            "this ENDR has no DUP, REPT or WHILE before it"
        ]
    );
}

#[test]
fn a_count_with_a_label_defined_later_is_refused_but_used() {
    // `DUP n` before `n equ 2` gave "[DUP/REPT] Forward reference", yet
    // 00 00 in the last pass.
    let mut host = host_with(|host| {
        host.forward.insert("n".to_owned(), 2);
    });
    let run = assemble_with(" DUP n\n nop\n EDUP\n", &mut host);
    assert_eq!(run.lines, ["nop", "nop"]);
    assert_eq!(
        run.problems,
        ["this DUP count uses a label defined further on"]
    );
    // A count with no value at all starts no repeat.
    let run = assemble(" DUP n\n nop\n EDUP\n");
    assert_eq!(
        run.problems,
        [
            "no value for `n`",
            "this EDUP has no DUP, REPT or WHILE before it"
        ]
    );
}

#[test]
fn an_index_counts_the_passes() {
    // `DUP 3, i` with `db i` gave 00 01 02, then `db i` after it 02.
    let mut host = TestHost::default();
    let run = assemble_with(" DUP 3, i\n db i\n EDUP\n", &mut host);
    assert_eq!(run.lines, ["db i", "db i", "db i"]);
    assert_eq!(host.events, ["i = 0", "i = 1", "i = 2"]);
    // An index that is an EQU: "Duplicate label", once, and the repeat
    // still ran: 05 05.
    let mut host = host_with(|host| host.fixed.push("i".to_owned()));
    let run = assemble_with(" DUP 2, i\n db i\n EDUP\n", &mut host);
    assert_eq!(run.lines.len(), 2);
    assert_eq!(run.problems, ["`i` is not a DEFL label"]);
    // A bad name: "invalid index variable name", and it ran: 01 01.
    let run = assemble(" DUP 2, 3\n db 1\n EDUP\n");
    assert_eq!(run.lines, ["db 1", "db 1"]);
    assert_eq!(run.problems, ["this is not a name for the index"]);
    // An empty body still sets the index each time.
    let mut host = TestHost::default();
    assert!(
        assemble_with(" DUP 2, j\n EDUP\n", &mut host)
            .lines
            .is_empty()
    );
    assert_eq!(host.events, ["j = 0", "j = 1"]);
}

#[test]
fn text_after_the_count_is_refused_but_the_repeat_runs() {
    // "[DUP] unexpected chars: x" both times, and 01 01.
    for text in [" DUP 2 x\n db 1\n EDUP\n", " DUP 2, i x\n db 1\n EDUP\n"] {
        let run = assemble(text);
        assert_eq!(run.lines, ["db 1", "db 1"], "{text:?}");
        assert_eq!(run.problems, ["unexpected text after the DUP"], "{text:?}");
    }
}

#[test]
fn a_repeat_inside_a_body_is_read_again_each_pass() {
    // gave 01 01 01 02 01 01 01 02.
    assert_eq!(
        lines(" DUP 2\n DUP 3\n db 1\n EDUP\n db 2\n EDUP\n"),
        [
            "db 1", "db 1", "db 1", "db 2", "db 1", "db 1", "db 1", "db 2"
        ]
    );
}

#[test]
fn defines_are_substituted_on_each_pass() {
    // gave 01 02 02.
    assert_eq!(
        lines(" define X 1\n DUP 3\n db X\n define+ X 2\n EDUP\n"),
        ["db 1", "db 2", "db 2"]
    );
    // gave 00 01 02.
    assert_eq!(
        lines(" DUP 3\n db __COUNTER__\n EDUP\n"),
        ["db 0", "db 1", "db 2"]
    );
    // A body keeps its own line numbers.
    assert_eq!(lines(" DUP 2\n db __LINE__\n EDUP\n"), ["db 2", "db 2"]);
}

#[test]
fn while_keeps_its_condition_as_first_substituted() {
    // `WHILE c < X` with X 3, redefined to 1 in the body, still ran three
    // times: 01 02 03.
    let mut host = host_with(|host| {
        host.turns.insert("c < 3".to_owned(), [1, 1, 1, 0].into());
    });
    let run = assemble_with(
        " define X 3\n WHILE c < X\n define+ X 1\n nop\n ENDW\n",
        &mut host,
    );
    assert_eq!(run.lines, ["nop", "nop", "nop"]);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
}

#[test]
fn while_stops_at_its_limit() {
    // `WHILE 1, 3` gave 00 00 00 00 and "[WHILE] infinite loop?"; with 0,
    // one 00.
    let run = assemble(" WHILE 1, 3\n nop\n ENDW\n");
    assert_eq!(run.lines.len(), 4);
    assert_eq!(
        run.problems,
        ["this WHILE has reached its limit, and is not ending"]
    );
    assert_eq!(assemble(" WHILE 1, 0\n nop\n ENDW\n").lines.len(), 1);
    // Without a limit it runs 100,001 times: an empty body, then 01.
    let run = assemble(" WHILE 1\n ENDW\n db 1\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(run.problems.len(), 1);
}

#[test]
fn a_bad_while_reads_its_body_but_never_runs_it() {
    // "[WHILE] Syntax error in <expression>", and nothing assembled.
    for (text, problem) in [
        (
            " WHILE 1, )\n nop\n ENDW\n",
            "this limit is not an expression",
        ),
        (
            " WHILE 1 2\n nop\n ENDW\n",
            "unexpected text after the condition",
        ),
        (
            " WHILE\n nop\n ENDW\n",
            "this condition is not an expression",
        ),
        (" WHILE 1, x\n nop\n ENDW\n", "no value for `x`"),
        (" WHILE x\n nop\n ENDW\n", "no value for `x`"),
    ] {
        let run = assemble(text);
        assert!(run.lines.is_empty(), "{text:?}");
        assert_eq!(run.problems, [problem], "{text:?}");
    }
    // A condition that loses its value later stops it.
    let mut host = host_with(|host| {
        host.turns.insert("go".to_owned(), [1].into());
    });
    let run = assemble_with(" WHILE go\n nop\n ENDW\n", &mut host);
    assert_eq!(run.lines, ["nop"]);
}

#[test]
fn while_with_a_label_defined_later_does_not_run() {
    // `WHILE n` before `n equ 0`: a warning, and nothing assembled.
    let mut host = host_with(|host| {
        host.forward.insert("n".to_owned(), 1);
    });
    let run = assemble_with(" WHILE n\n nop\n ENDW\n", &mut host);
    assert!(run.lines.is_empty());
    assert!(run.problems.is_empty());
}

#[test]
fn a_label_on_a_repeat_line_reaches_the_host_first() {
    // `lbl DUP 2` defined lbl at 0: 01 01 00 00.
    assert_eq!(
        lines("lbl DUP 2\n db 1\n EDUP\n"),
        ["label: lbl DUP 2", "db 1", "db 1"]
    );
    // The host has the label before the count is evaluated.
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        "lbl DUP 1\n nop\n EDUP\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    );
    let label = runner.next_line(&mut host).expect("the label");
    assert!(label.label_only());
    assert_eq!(host.evaluated, 0);
    assert!(runner.next_line(&mut host).is_some());
    assert_eq!(host.evaluated, 1);
    // A label on the end line is read past and never defined: "Label not
    // found: lbl".
    assert_eq!(lines(" DUP 2\n db 1\nlbl EDUP\n"), ["db 1", "db 1"]);
    assert_eq!(lines(" DUP 2\n db 1\nx: EDUP\n"), ["db 1", "db 1"]);
}

#[test]
fn an_end_word_is_read_as_getinstr_reads_it() {
    // In column 0 it is a label, so the body runs on: 01 02 01 02, with
    // EDUP a duplicate label.
    assert_eq!(
        lines(" DUP 2\n db 1\nEDUP\n db 2\n EDUP\n"),
        ["db 1", "EDUP", "db 2", "db 1", "EDUP", "db 2"]
    );
    // Text after it is ignored: 01 01 02.
    assert_eq!(
        lines(" DUP 2\n db 1\n EDUP junk\n db 2\n"),
        ["db 1", "db 1", "db 2"]
    );
    // The word ends at a character that is not a letter or digit: 01 01,
    // then 02 and an EDUP with no repeat.
    let run = assemble(" DUP 2\n db 1\n edup+1\n db 2\n EDUP\n");
    assert_eq!(run.lines, ["db 1", "db 1", "db 2"]);
    assert_eq!(
        run.problems,
        ["this EDUP has no DUP, REPT or WHILE before it"]
    );
    // A colon after it splits the line, so it still ends the body: 01 01
    // 02, then an EDUP with no repeat.
    let run = assemble(" DUP 2\n db 1\n edup:\n db 2\n EDUP\n");
    assert_eq!(run.lines, ["db 1", "db 1", "db 2"]);
    assert_eq!(run.problems.len(), 1);
    // Mixed case is no end word.
    assert_eq!(
        lines(" DUP 2\n db 1\n Edup\n EDUP\n"),
        ["db 1", "Edup", "db 1", "Edup"]
    );
    // ENDM ends a repeat too, with a warning: 01 01.
    assert_eq!(lines(" DUP 2\n db 1\n ENDM\n"), ["db 1", "db 1"]);
    // So does an end word after a colon.
    assert_eq!(
        lines(" DUP 2 : db 1 : EDUP : db 2\n"),
        ["db 1", "db 1", "db 2"]
    );
}

#[test]
fn an_end_word_needs_a_repeat() {
    // "[EDUP/ENDR/ENDW] End repeat without repeat", then 01.
    let run = assemble(" EDUP\n db 1\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(
        run.problems,
        ["this EDUP has no DUP, REPT or WHILE before it"]
    );
    // A body with no end: "missing EDUP/ENDR", and nothing assembled.
    let run = assemble(" DUP 2\n db 1\n");
    assert!(run.lines.is_empty());
    assert_eq!(run.problems, ["this DUP has no EDUP, ENDR or ENDW"]);
}

#[test]
fn a_block_must_end_within_one_pass() {
    // `DUP 2, i` with `IF i` gave 02 01.
    assert_eq!(
        lines(" DUP 2, i\n IF i\n db 1\n ELSE\n db 2\n ENDIF\n EDUP\n"),
        ["db 2", "db 1"]
    );
    // An `IF` left open: "[IF] No ENDIF" on each pass, and 01 01 02.
    let run = assemble(" DUP 2\n IF 1\n db 1\n EDUP\n db 2\n");
    assert_eq!(run.lines, ["db 1", "db 1", "db 2"]);
    assert_eq!(
        run.problems,
        ["this IF has no ENDIF", "this IF has no ENDIF"]
    );
    // An `ENDIF` whose `IF` is outside ends the repeat: 01 03, and the IF
    // has no ENDIF.
    let run = assemble(" IF 1\n DUP 3\n db 1\n ENDIF\n db 2\n EDUP\n db 3\n");
    assert_eq!(run.lines, ["db 1", "db 3"]);
    assert_eq!(
        run.problems,
        [
            "this ENDIF has no IF before it",
            "a conditional block must start and end inside its repeat",
            "this IF has no ENDIF"
        ]
    );
    // A `WHILE` ended that way reaches its limit too: 01 03.
    let run = assemble(" IF 1\n WHILE 1\n db 1\n ENDIF\n ENDW\n db 3\n");
    assert_eq!(run.lines, ["db 1", "db 3"]);
    assert_eq!(run.problems.len(), 4, "{:?}", run.problems);
    assert!(
        run.problems
            .contains(&"this WHILE has reached its limit, and is not ending".to_owned())
    );
}

#[test]
fn a_repeat_in_a_skipped_branch_is_skipped() {
    // gave 02.
    assert_eq!(
        lines(" IF 0\n DUP 2\n db 1\n EDUP\n ENDIF\n db 2\n"),
        ["db 2"]
    );
}

#[test]
fn end_stops_a_repeat() {
    // gave 01.
    assert_eq!(
        lines(" DUP 3\n db 1\n END\n db 2\n EDUP\n db 3\n"),
        ["db 1", "END"]
    );
    // After END in a macro, the rest of its body runs, but a repeat in it
    // does not: 02.
    assert_eq!(
        lines("m MACRO\n END\n DUP 2\n db 1\n EDUP\n db 2\n ENDM\n m\n"),
        ["END", "db 2"]
    );
}

#[test]
fn a_repeat_runs_in_a_macro() {
    // gave 07 07.
    assert_eq!(
        lines("m MACRO a\n DUP 2\n db a\n EDUP\n ENDM\n m 7\n"),
        ["db 7", "db 7"]
    );
    // A body read past the end of the macro's: its arguments are gone when
    // it runs, so "Label not found: a", and 00 09 00 09.
    assert_eq!(
        lines("m MACRO a\n DUP 2\n db a\n ENDM\n m 7\n db 9\n EDUP\n"),
        ["db a", "db 9", "db a", "db 9"]
    );
    // No macro may be defined in a repeat: "No macro definitions allowed
    // here" on each pass, and 01 01 02.
    let run = assemble(" DUP 2\nm MACRO\n db 1\n ENDM\n db 2\n EDUP\n");
    assert_eq!(run.lines, ["db 1", "db 1", "db 2"]);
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
fn a_body_may_cross_a_file_boundary() {
    // `INCLUDE` in a body runs on each pass: 05 06 01 05 06 01 09.
    let files = [
        (
            "main.asm",
            " DUP 2\n include \"a.asm\"\n db 1\n EDUP\n db 9\n",
        ),
        ("a.asm", " db 5\n db 6\n"),
    ];
    let run = run_files(&files, &mut TestHost::default());
    assert_eq!(
        run.lines,
        ["db 5", "db 6", "db 1", "db 5", "db 6", "db 1", "db 9"]
    );
    // A body may start in an included file and end after it: 01 02 01 02
    // 03.
    let files = [
        ("main.asm", " include \"b.asm\"\n db 2\n EDUP\n db 3\n"),
        ("b.asm", " DUP 2\n db 1\n"),
    ];
    let run = run_files(&files, &mut TestHost::default());
    assert_eq!(run.lines, ["db 1", "db 2", "db 1", "db 2", "db 3"]);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
}

#[test]
fn a_block_comment_carries_across_passes() {
    // `db 1 /*` in a body, then ` */ db 2` after it, gave 01: the second
    // pass is inside the comment.
    assert_eq!(
        lines(" DUP 2\n db 1 /*\n EDUP\n */ db 2\n EDUP\n"),
        ["db 1"]
    );
}

#[test]
fn lines_brought_in_trace_back_to_the_body_and_the_repeat() {
    let text = " DUP 2\n db 5\n EDUP\n";
    let mut runner = Runner::new(
        "main.asm",
        text,
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    );
    let mut host = TestHost::default();
    let _ = runner.next_line(&mut host).expect("the first pass");
    let line = runner.next_line(&mut host).expect("the second pass");
    let five = line.line().syntax().text().find('5').expect("the value");
    let at = Span::new(
        line.text(),
        TextRange::at(TextSize::try_from(five).expect("short"), TextSize::new(1)).expect("fits"),
    );
    let provenance = runner.provenance();
    let written = provenance.trace(at).expect("written in the file");
    assert_eq!(
        &text[written.range().start().to_usize()..written.range().end().to_usize()],
        "5"
    );
    let sites = provenance.sites(at);
    assert_eq!(sites.len(), 1, "{sites:?}");
    let repeat = provenance.trace(sites[0]).expect("the repeat's line");
    assert_eq!(
        &text[repeat.range().start().to_usize()..repeat.range().end().to_usize()],
        " DUP 2"
    );
}

#[test]
fn too_many_repeated_lines_stop_the_run() {
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        "m MACRO\n DUP 100\n nop\n EDUP\n ENDM\n m\n db 1\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    );
    runner.max_repeated = 20;
    let mut count = 0;
    while runner.next_line(&mut host).is_some() {
        count += 1;
    }
    assert!((9..=11).contains(&count), "{count}");
    let unsupported: Vec<_> = runner
        .diagnostics()
        .into_iter()
        .filter(|(_, d)| d.kind() == DiagnosticKind::Unsupported)
        .collect();
    assert_eq!(unsupported.len(), 1);
    assert_eq!(host.events, ["enter m", "leave"], "the macro is left");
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
    );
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
