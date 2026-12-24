//! Macros and `DEFARRAY`. Each case was measured on SjASMPlus 1.24.0; what
//! it assembled is in the comments.

use super::*;

#[test]
fn a_macro_is_named_by_its_label_or_after_macro() {
    // Both gave 01 02.
    assert_eq!(lines("m MACRO a,b\n db a,b\n ENDM\n m 1,2\n"), ["db 1,2"]);
    assert_eq!(lines(" MACRO m a, b\n db a,b\n ENDM\n m 1,2\n"), ["db 1,2"]);
    // No parameters: 00.
    assert_eq!(lines("m MACRO\n nop\n ENDM\n m\n"), ["nop"]);
    // Spaces around commas: 01 02 03.
    assert_eq!(
        lines("m MACRO a, b , c\n db a,b,c\n ENDM\n m 1,2,3\n"),
        ["db 1,2,3"]
    );
}

#[test]
fn a_bad_name_or_parameter_is_refused() {
    // "[MACRO] Illegal macroname", and then the body runs, so its ENDM has
    // no MACRO.
    for text in [" MACRO m+1 a\n ENDM\n", " MACRO\n ENDM\n"] {
        assert_eq!(
            assemble(text).problems,
            [
                "this MACRO has no good name",
                "this ENDM has no MACRO before it"
            ],
            "{text:?}"
        );
    }
    // "Illegal argument name" and "Duplicate argument name".
    assert_eq!(
        assemble("m MACRO a, 1b\n ENDM\n").problems,
        ["this is not a parameter name"]
    );
    assert_eq!(
        assemble("m MACRO a, a\n ENDM\n").problems,
        ["the parameter `a` is named twice"]
    );
    assert_eq!(
        assemble("m MACRO a b\n ENDM\n").problems,
        ["unexpected text after the parameters"]
    );
    // "Duplicate macroname": the second body runs too.
    assert_eq!(
        assemble("m MACRO\n ENDM\nm MACRO\n ENDM\n").problems,
        [
            "the macro `m` is already defined",
            "this ENDM has no MACRO before it"
        ]
    );
}

#[test]
fn a_body_ends_at_the_first_line_starting_with_endm() {
    // `.endm` and `ENDM` in column 0 end it: 01 each time.
    assert_eq!(lines("m MACRO\n db 1\n .endm\n m\n"), ["db 1"]);
    assert_eq!(lines("m MACRO\n db 1\nENDM\n m\n"), ["db 1"]);
    // `x: ENDM` does not: it runs, refused, and the next ENDM ends it: 01 02.
    let run = assemble("m MACRO\n db 1\nx: ENDM\n db 2\n ENDM\n m\n");
    assert_eq!(run.lines, ["db 1", "label: x: ENDM", "db 2"]);
    assert_eq!(run.problems, ["this ENDM has no MACRO before it"]);
    // An ENDIF inside the body is part of it: 01.
    assert_eq!(
        lines(" IF 1\nm MACRO\n ENDIF\n ENDM\n ENDIF\n db 1\n"),
        ["db 1"]
    );
    // Text after ENDM: "Unexpected: junk".
    assert_eq!(
        assemble("m MACRO\n nop\n ENDM junk\n m\n").problems,
        ["unexpected text after ENDM"]
    );
    // No ENDM: "Unexpected end of macro".
    assert_eq!(
        assemble("m MACRO\n nop\n").problems,
        ["this MACRO has no ENDM"]
    );
    // ENDM alone: "[ENDM] End macro without macro".
    assert_eq!(
        assemble(" ENDM\n").problems,
        ["this ENDM has no MACRO before it"]
    );
}

#[test]
fn a_body_is_read_from_its_own_file() {
    // An ENDM in an included file does not end it: "Unexpected end of
    // macro".
    let run = run_files(
        &[
            (
                "main.asm",
                "m MACRO\n db 1\n include \"e.asm\"\n db 3\n m\n",
            ),
            ("e.asm", " ENDM\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.problems, ["this MACRO has no ENDM"]);
    // A macro defined in an included file works: 07.
    let run = run_files(
        &[
            ("main.asm", " include \"m.asm\"\n m\n"),
            ("m.asm", "m MACRO\n db 7\n ENDM\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db 7"]);
    // An included file inside a body sees the arguments: 05.
    let run = run_files(
        &[
            ("main.asm", "m MACRO x\n include \"a.asm\"\n ENDM\n m 5\n"),
            ("a.asm", " db x\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db 5"]);
}

#[test]
fn arguments_are_positional_or_all_named() {
    // `m b=2, a=1` gave 01 02.
    assert_eq!(
        lines("m MACRO a,b\n db a,b\n ENDM\n m b=2, a=1\n"),
        ["db 1,2"]
    );
    // Mixed: "Named arguments must be used for all parameters or none".
    for call in [" m 1, b=2", " m a=1, 2"] {
        let text = format!("m MACRO a,b\n db a,b\n ENDM\n{call}\n");
        assert_eq!(
            assemble(&text).problems,
            ["the arguments of `m` must all be named, or none"],
            "{call}"
        );
    }
    // "Invalid named argument" and "Duplicate named argument".
    assert_eq!(
        assemble("m MACRO a,b\n ENDM\n m a=1,c=2\n").problems,
        ["`c` is not a parameter of `m`"]
    );
    assert_eq!(
        assemble("m MACRO a,b\n ENDM\n m a=1,a=2\n").problems,
        ["the argument `a` is given twice"]
    );
    // Once the first is named, `b==2` is no name: refused as mixed.
    assert_eq!(
        assemble("m MACRO a,b\n db a,b\n ENDM\n m a=1, b==2\n").problems,
        ["the arguments of `m` must all be named, or none"]
    );
    // `x==1` is a comparison, not a name: ff.
    assert_eq!(lines("m MACRO a\n db a\n ENDM\n m x==1\n"), ["db x==1"]);
}

#[test]
fn a_call_needs_one_argument_per_parameter() {
    // "Too many arguments for macro" and "Not enough arguments for macro".
    assert_eq!(
        assemble("m MACRO a\n db a\n ENDM\n m 1,2\n").problems,
        ["too many arguments for `m`"]
    );
    assert_eq!(
        assemble("m MACRO a,b\n db a\n ENDM\n m 1\n").problems,
        ["not enough arguments for `m`"]
    );
    assert_eq!(
        assemble("m MACRO\n nop\n ENDM\n m 1\n").problems,
        ["too many arguments for `m`"]
    );
    // Two commas together end the arguments: `m 1,,3` had not enough, while
    // `m 1, ,3` passed an empty one.
    let body = "m MACRO a,b,c\n db 1 a,2 b,3 c\n ENDM\n";
    assert_eq!(
        assemble(&format!("{body} m 1,,3\n")).problems,
        ["not enough arguments for `m`"]
    );
    // The body then reads `db 1 1,2 ,3 3`, which SjASMPlus refused.
    assert_eq!(
        assemble(&format!("{body} m 1, ,3\n")).lines,
        ["db 1 1,2 ,3 3"]
    );
    // An empty first argument: `m ,2` gave 01 02.
    assert_eq!(
        lines("m MACRO a,b\n db 1 a, b\n ENDM\n m ,2\n"),
        ["db 1 , 2"]
    );
    // An angle left open: "Not enough arguments".
    assert_eq!(
        assemble("m MACRO a\n db 1\n ENDM\n m <1\n").problems,
        ["not enough arguments for `m`"]
    );
}

#[test]
fn argument_forms_reach_the_body() {
    let body = "m MACRO a\n db a\n ENDM\n";
    // `<1,2>` gave 01 02, `"x,y"` 78 2c 79, `1'000` e8 03 in a `dw`.
    for (arg, line) in [
        ("<1,2>", "db 1,2"),
        ("<1!>2>", "db 1>2"),
        ("\"x,y\"", "db \"x,y\""),
        ("1'000", "db 1'000"),
        ("2   ", "db 2"),
    ] {
        assert_eq!(lines(&format!("{body} m {arg}\n")), [line], "{arg}");
    }
    // Arguments split names as defines do: `lbl_a` with a=5 is `lbl_5`.
    assert_eq!(
        lines("m MACRO a\nlbl_a: db 1\n ENDM\n m 5\n"),
        ["lbl_5: db 1"]
    );
    // Names are case-sensitive: `db A` stayed `A`, which was 3.
    assert_eq!(lines("m MACRO a\n db A\n ENDM\n m 5\n"), ["db A"]);
    // In a DEFINE line, arguments are still substituted: 09.
    assert_eq!(
        lines("m MACRO a\n DEFINE V a\n ENDM\n m 9\n db V\n"),
        ["db 9"]
    );
}

#[test]
fn a_nested_call_keeps_the_outer_arguments() {
    // `outer 7` calling `inner`, whose body is `db x`, gave 07.
    let defs = "inner MACRO\n db x\n ENDM\nouter MACRO x\n inner\n ENDM\n";
    assert_eq!(lines(&format!("{defs} outer 7\n")), ["db 7"]);
    // A call from outside any macro starts afresh: "Label not found: x".
    assert_eq!(
        lines(&format!("{defs} outer 7\n inner\n")),
        ["db 7", "db x"]
    );
    // An inner argument hides an outer one of the same name: 05 09.
    let defs = "inner MACRO x\n db x\n ENDM\nouter MACRO x, y\n inner 5\n db y\n ENDM\n";
    assert_eq!(lines(&format!("{defs} outer 7, 9\n")), ["db 5", "db 9"]);
}

#[test]
fn a_macro_calling_itself_keeps_one_scope_of_arguments() {
    // Each level would otherwise copy every level's arguments around it,
    // which ran a fuzzed program out of memory.
    let mut runner = Runner::new(
        "main.asm",
        "r MACRO a, b\n db b\n r a, b\n ENDM\n r 1, 2\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let mut host = TestHost::default();
    let mut levels = 0;
    while runner.next_line(&mut host).is_some() {
        for frame in &runner.frames {
            if let Source::Macro(call) = &frame.source {
                assert_eq!(call.args.len(), 2);
            }
        }
        levels += 1;
    }
    assert_eq!(levels, 512);
}

#[test]
fn a_macro_runs_conditionals_in_its_body() {
    // gave 01 02.
    let text = "m MACRO a\n IF a\n db 1\n ELSE\n db 2\n ENDIF\n ENDM\n m 1\n m 0\n";
    assert_eq!(lines(text), ["db 1", "db 2"]);
    // A block left open in a body is refused when it ends, and an ENDIF
    // outside cannot close it: "[IF] No ENDIF", then "ENDIF without IF".
    let run = assemble("m MACRO\n IF 1\n ENDM\n m\n ENDIF\n");
    assert_eq!(
        run.problems,
        ["this IF has no ENDIF", "this ENDIF has no IF before it"]
    );
}

#[test]
fn end_lets_the_running_body_finish() {
    // `db 1`, `END`, `db 2` in the body, then `db 3` after the call: 01 02.
    assert_eq!(
        lines("m MACRO\n db 1\n END\n db 2\n ENDM\n m\n db 3\n"),
        ["db 1", "END", "db 2"]
    );
}

#[test]
fn a_macro_cannot_be_defined_inside_a_running_one() {
    // "[MACRO] No macro definitions allowed here", once the outer body ends
    // at the first ENDM and the second has no MACRO.
    let run = assemble("m MACRO\nn MACRO\n ENDM\n ENDM\n m\n");
    assert_eq!(
        run.problems,
        [
            "this ENDM has no MACRO before it",
            "a MACRO cannot be defined inside a macro or repeat"
        ]
    );
}

#[test]
fn macros_come_before_instructions() {
    // `nop` as a macro gave 09, and `@nop` the instruction, 00.
    assert_eq!(
        lines("nop MACRO\n db 9\n ENDM\n nop\n @nop\n"),
        ["db 9", "@nop"]
    );
    // A macro used before it is defined is no macro: "Unrecognized
    // instruction".
    assert_eq!(assemble(" m\nm MACRO\n db 1\n ENDM\n").lines, ["m"]);
}

#[test]
fn the_body_keeps_its_own_line_numbers() {
    // `db __LINE__` on line 2 of the file gave 02 though called on line 5.
    assert_eq!(
        lines("m MACRO\n db __LINE__\n ENDM\n nop\n m\n"),
        ["nop", "db 2"]
    );
}

#[test]
fn a_label_on_a_call_reaches_the_host_first() {
    // `lbl m` defined lbl: 00 00 00.
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        "m MACRO\n nop\n ENDM\nlbl m\n m : m\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let label = runner.next_line(&mut host).expect("the label");
    assert!(label.label_only());
    assert!(host.events.is_empty());
    let mut rest = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        rest.push(line.line().syntax().text().trim().to_owned());
    }
    assert_eq!(rest, ["nop", "nop", "nop"]);
    assert_eq!(
        host.events,
        ["enter m", "leave", "enter m", "leave", "enter m", "leave"]
    );
}

#[test]
fn deep_nesting_is_reported_as_unsupported() {
    // A macro that calls itself without end crashed SjASMPlus 1.24.0 past
    // 539 calls.
    let mut host = TestHost::default();
    let run = run_files(&[("main.asm", "r MACRO\n r\n ENDM\n r\n")], &mut host);
    assert!(run.lines.is_empty());
    assert!(run.problems.is_empty());
    assert_eq!(run.unsupported.len(), 1);
    assert!(run.unsupported[0].starts_with("macro calls nest more than 512 deep"));
    let entered = host
        .events
        .iter()
        .filter(|e| e.starts_with("enter"))
        .count();
    assert_eq!(entered, 512);
    assert_eq!(host.events.len(), 1024, "each call is left as well");
}

#[test]
fn a_macro_that_calls_itself_twice_stops_at_the_depth_limit() {
    // Carrying on at the limit would double the calls at every level.
    let mut host = TestHost::default();
    let run = run_files(
        &[("main.asm", "r MACRO\n r\n r\n ENDM\n r\n nop\n")],
        &mut host,
    );
    assert!(run.lines.is_empty(), "nothing runs after the limit");
    assert_eq!(run.unsupported.len(), 1);
    assert_eq!(
        host.events.len(),
        1024,
        "each call is entered once and left"
    );
}

#[test]
fn a_program_that_makes_too_much_text_stops() {
    let mut runner = Runner::new(
        "main.asm",
        "m MACRO a\n db a\n m a+1\n ENDM\n m 1\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    runner.max_text = 1000;
    let mut host = TestHost::default();
    let mut lines = 0;
    while runner.next_line(&mut host).is_some() {
        lines += 1;
    }
    assert!((1..100).contains(&lines), "{lines} lines ran");
    let diagnostics = runner.diagnostics();
    let (_, last) = diagnostics.last().expect("the stop is reported");
    assert!(last.message().contains("more than 1000 bytes of text"));
}

#[test]
fn arguments_trace_back_through_the_call() {
    let mut runner = Runner::new(
        "main.asm",
        "m MACRO a\n db a\n ENDM\n m 5\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let line = runner.next_line(&mut TestHost::default()).expect("a line");
    let five = line.line().syntax().text().find('5').expect("substituted");
    let at = Span::new(
        line.text(),
        TextRange::at(TextSize::try_from(five).expect("short"), TextSize::new(1)).expect("fits"),
    );
    let provenance = runner.provenance();
    // Written in the call, on line 4.
    assert_eq!(
        provenance.trace(at),
        Some(Span::new(
            TextId::File(FileId::new(0)),
            TextRange::new(TextSize::new(25), TextSize::new(26)).expect("ordered")
        ))
    );
    // Brought in where `a` stands in the body, which the call brought in.
    let sites = provenance.sites(at);
    assert_eq!(sites.len(), 2, "{sites:?}");
    let body = provenance.trace(sites[0]).expect("written in the body");
    assert_eq!(
        body.range(),
        TextRange::new(TextSize::new(14), TextSize::new(15)).expect("ordered")
    );
    let call = provenance.trace(sites[1]).expect("written in the call");
    assert_eq!(
        call.range(),
        TextRange::new(TextSize::new(22), TextSize::new(26)).expect("ordered")
    );
}

#[test]
fn defarray_reads_its_items_as_arguments() {
    // `DEFARRAY arr 1, "x,y", <2,3>` gave 01, 78 2c 79, then 02 03.
    assert_eq!(
        lines(" DEFARRAY arr 1, \"x,y\", <2,3>\n db arr[0], arr[1], arr[2]\n"),
        ["db 1, \"x,y\", 2,3"]
    );
    // DEFARRAY+ adds to the end: 02 02.
    assert_eq!(
        lines(" DEFARRAY arr 1\n DEFARRAY+ arr 2\n db arr[1], arr[#]\n"),
        ["db 2, 2"]
    );
    // Two commas give an empty item: arr[#] was 3.
    assert_eq!(lines(" DEFARRAY arr 1,,3\n db arr[#]\n"), ["db 3"]);
    // Text with no comma joins the item: `1 junk` is one item.
    assert_eq!(
        assemble(" DEFARRAY arr 1 junk\n db arr[0]\n").lines,
        ["db 1 junk"]
    );
}

/// Has no value yet for any name.
struct Later;

impl Host for Later {
    fn evaluate(&mut self, _: &Expr) -> Result<i64, String> {
        Ok(-4)
    }

    fn evaluate_member(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.evaluate(expr).map(|value| Evaluated::new(value, true))
    }

    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.evaluate_member(expr)
    }

    fn is_used(&mut self, _: Option<&str>) -> bool {
        false
    }

    fn set_index(&mut self, _: &str, _: i64) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn defarray_waits_for_an_index_with_a_name_not_known_yet() {
    // In `a[.ii+i?]` a macro's `i?` is swapped in after the array is first
    // looked at. The -4 a pass gives without it is no index.
    let source = " defarray a 2,3\n db a[x-4]\n";
    let mut runner = Runner::new(
        "main.asm",
        source,
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a program");
    let mut last = String::new();
    while let Some(line) = runner.next_line(&mut Later) {
        last = line.line().syntax().text().to_string();
    }
    assert_eq!(last.trim(), "db a[x-4]");
    let diagnostics = runner.diagnostics();
    let said: Vec<&str> = diagnostics
        .iter()
        .map(|(_, problem)| problem.message())
        .collect();
    // The array left as written is no operand, and that is all that is wrong.
    assert_eq!(said, ["expected `,`, `:` or the end of the line"]);
}

#[test]
fn defarray_refuses_what_sjasmplus_refuses() {
    for (text, problem) in [
        (" DEFARRAY arr\n", "DEFARRAY needs at least one item"),
        (
            " DEFARRAY arr<1>\n",
            "DEFARRAY needs a blank before its first item",
        ),
        (" DEFARRAY\tarr\n", "DEFARRAY needs at least one item"),
        (" DEFARRAY 1x 2\n", "DEFARRAY needs a name"),
        // The name needs a blank before it, after the `+` too.
        (" DEFARRAY+arr 2\n", "DEFARRAY needs a name"),
        (" DEFARRAY arr \"x\n", "this DEFARRAY item has no end"),
        (" DEFARRAY+ arr 1\n", "`arr` is not an array"),
        (" DEFINE arr 1\n DEFARRAY+ arr 1\n", "`arr` is not an array"),
        (
            " DEFARRAY arr 1\n DEFARRAY arr 2\n",
            "`arr` is already defined; its value is replaced",
        ),
    ] {
        assert_eq!(assemble(text).problems, [problem], "{text:?}");
    }
}

#[test]
fn an_array_index_is_evaluated_by_the_host() {
    // `arr[i-1]` with i = 2 gave 14.
    let mut host = TestHost {
        values: HashMap::from([("i-1".to_owned(), 1), ("( 1 )".to_owned(), 1)]),
        ..TestHost::default()
    };
    let run = run_files(
        &[(
            "main.asm",
            " DEFARRAY arr 10, 20\n db arr[i-1], arr[( 1 )], arr[later], arr[1,2]\n",
        )],
        &mut host,
    );
    assert_eq!(run.lines, ["db 20, 20, arr[later], arr[1,2]"]);
    // Square brackets are no expression: `arr[[1]]` was a syntax error.
    let mut host = TestHost {
        values: HashMap::from([("1".to_owned(), 1), ("\"]\"".to_owned(), 1)]),
        ..TestHost::default()
    };
    let run = run_files(
        &[(
            "main.asm",
            " DEFARRAY arr 10, 20\n db arr[[1]], arr[\"]\"]\n",
        )],
        &mut host,
    );
    assert_eq!(run.lines, ["db arr[[1]], 20"]);
}
