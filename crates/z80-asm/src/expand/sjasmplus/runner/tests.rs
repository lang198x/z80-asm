//! Each case was measured on SjASMPlus 1.24.0; what it assembled is in the
//! comments.

use std::collections::{HashMap, VecDeque};

use lang198x_syntax::{DiagnosticKind, TextId};

use super::*;

/// A host that knows numbers, and the values and used labels it is given.
#[derive(Default)]
struct TestHost {
    values: HashMap<String, i64>,
    used: Vec<String>,
    asked: Vec<Option<String>>,
    evaluated: usize,
    /// `enter NAME`, `leave` and `NAME = VALUE` for an index, as the
    /// runner reports them.
    events: Vec<String>,
    /// Values a repeat's expression takes in turn, by its text.
    turns: HashMap<String, VecDeque<i64>>,
    /// Labels that have no value yet, with the value they are given.
    forward: HashMap<String, i64>,
    /// Labels an index cannot be.
    fixed: Vec<String>,
}

impl Host for TestHost {
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String> {
        self.evaluated += 1;
        let text = expr.syntax().text().trim().to_owned();
        let bare = text.trim_start_matches('(').trim_end_matches(')');
        bare.parse()
            .ok()
            .or_else(|| self.values.get(&text).copied())
            .ok_or_else(|| format!("no value for `{text}`"))
    }

    fn evaluate_condition(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        let text = expr.syntax().text().trim().to_owned();
        if let Some(&value) = self.forward.get(&text) {
            return Ok(Evaluated {
                value,
                forward: true,
                moves: None,
            });
        }
        self.evaluate(expr).map(|value| Evaluated {
            value,
            forward: false,
            moves: None,
        })
    }

    fn is_used(&mut self, name: Option<&str>) -> bool {
        self.asked.push(name.map(str::to_owned));
        name.is_some_and(|name| self.used.iter().any(|used| used == name))
    }

    fn enter_macro(&mut self, name: &str) {
        self.events.push(format!("enter {name}"));
    }

    fn leave_macro(&mut self) {
        self.events.push("leave".to_owned());
    }

    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        let text = expr.syntax().text().trim().to_owned();
        if let Some(turns) = self.turns.get_mut(&text) {
            let value = turns.pop_front().unwrap_or(0);
            return Ok(Evaluated {
                value,
                forward: false,
                moves: None,
            });
        }
        if let Some(&value) = self.forward.get(&text) {
            return Ok(Evaluated {
                value,
                forward: true,
                moves: None,
            });
        }
        self.evaluate(expr).map(|value| Evaluated {
            value,
            forward: false,
            moves: None,
        })
    }

    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String> {
        self.events.push(format!("{name} = {value}"));
        if self.fixed.iter().any(|fixed| fixed == name) {
            return Err(format!("`{name}` is not a DEFL label"));
        }
        self.values.insert(name.to_owned(), value);
        Ok(())
    }
}

struct Run {
    /// Each line handed over, trimmed, with `label:` for a label-only line.
    lines: Vec<String>,
    problems: Vec<String>,
    unsupported: Vec<String>,
    /// Each warning the runner gave.
    warnings: Vec<String>,
}

fn run_files(files: &[(&str, &str)], host: &mut TestHost) -> Run {
    let files: HashMap<&str, &str> = files.iter().copied().collect();
    let root = files.get("main.asm").copied().unwrap_or("");
    let mut runner = Runner::new(
        "main.asm",
        root,
        Vec::new(),
        |path: &str| files.get(path).map(|text| (*text).to_owned()),
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let mut lines = Vec::new();
    while let Some(line) = runner.next_line(host) {
        let text = line.line().syntax().text().trim().to_owned();
        lines.push(if line.label_only() {
            format!("label: {text}")
        } else {
            text
        });
    }
    let warnings = runner
        .take_warnings()
        .into_iter()
        .map(|(_, warning)| warning.message())
        .collect();
    let diagnostics = runner.diagnostics();
    let pick = |kind: DiagnosticKind| {
        diagnostics
            .iter()
            .filter(|(_, d)| d.kind() == kind)
            .map(|(_, d)| d.message().to_owned())
            .collect()
    };
    Run {
        lines,
        problems: pick(DiagnosticKind::Invalid),
        unsupported: pick(DiagnosticKind::Unsupported),
        warnings,
    }
}

fn assemble(text: &str) -> Run {
    run_files(&[("main.asm", text)], &mut TestHost::default())
}

fn lines(text: &str) -> Vec<String> {
    let run = assemble(text);
    assert!(run.problems.is_empty(), "{text:?}: {:?}", run.problems);
    run.lines
}

#[test]
fn if_and_ifn_choose_a_branch() {
    // `IF 1`/`ELSE` gave 01, `IF 0`/`ELSE` 04, and `IFN 0` 01.
    let text = " IF 1\n db 1\n ELSE\n db 2\n ENDIF\n IF 0\n db 3\n ELSE\n db 4\n ENDIF\n IFN 0\n db 5\n ENDIF\n";
    assert_eq!(lines(text), ["db 1", "db 4", "db 5"]);
}

#[test]
fn elseif_takes_the_first_true_branch() {
    // gave 03.
    let text = " IF 0\n db 1\n ELSEIF 0\n db 2\n ELSEIF 1\n db 3\n ELSEIF 1\n db 4\n ELSE\n db 5\n ENDIF\n";
    assert_eq!(lines(text), ["db 3"]);
    // After a true branch the condition is not read: `ELSEIF )(` gave 01.
    assert_eq!(lines(" IF 1\n db 1\n ELSEIF )(\n db 2\n ENDIF\n"), ["db 1"]);
    // When it is read, a bad condition is refused, and no later branch
    // runs: nothing was assembled.
    let run = assemble(" IF 0\n db 1\n ELSEIF )(\n db 2\n ELSE\n db 3\n ENDIF\n");
    assert!(run.lines.is_empty());
    assert!(!run.problems.is_empty());
}

#[test]
fn skipped_branches_count_nested_blocks() {
    // gave 03.
    assert_eq!(
        lines(" IF 0\n IF 1\n db 1\n ENDIF\n db 2\n ENDIF\n db 3\n"),
        ["db 3"]
    );
    // A block after a colon counts too: gave 02.
    assert_eq!(
        lines(" IF 0\n nop : IF 1\n ENDIF\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
    // So does one after a label: gave 02.
    assert_eq!(
        lines(" IF 0\nlbl: IF 1\n ENDIF\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
    // A longer word is no `IF`: gave 02.
    assert_eq!(lines(" IF 0\n IFX\n ENDIF\n db 2\n"), ["db 2"]);
}

#[test]
fn a_running_branch_needs_its_word_first() {
    // `lbl: ENDIF` after `IF 1` was refused as an ENDIF with no IF, and the
    // IF was then left open: 01 02.
    let run = assemble(" IF 1\n db 1\nlbl: ENDIF\n db 2\n");
    assert_eq!(run.lines, ["db 1", "label: lbl: ENDIF", "db 2"]);
    assert_eq!(
        run.problems,
        ["this ENDIF has no IF before it", "this IF has no ENDIF"]
    );
    // In column 0 the word still counts: gave 01 02.
    assert_eq!(lines(" IF 1\n db 1\nENDIF\n db 2\n"), ["db 1", "db 2"]);
}

#[test]
fn a_skipped_branch_skips_a_label_first() {
    // `lbl: ENDIF` after `IF 0` ended the block: 02.
    assert_eq!(lines(" IF 0\n db 1\nlbl: ENDIF\n db 2\n"), ["db 2"]);
    // An `ENDIF` in column 0 reads as that label, so it was not seen: "[IF]
    // No ENDIF". Neither was `.endif` there, nor an `IF` in column 0.
    for text in [
        " IF 0\n db 1\nENDIF\n db 2\n",
        " IF 0\n db 1\n.endif\n db 2\n",
    ] {
        let run = assemble(text);
        assert!(run.lines.is_empty(), "{text:?}");
        assert_eq!(run.problems, ["this IF has no ENDIF"], "{text:?}");
    }
    let run = assemble(" IF 0\nIF 1\n ENDIF\n db 1\n ENDIF\n db 2\n");
    assert_eq!(run.lines, ["db 1", "db 2"]);
    assert_eq!(run.problems, ["this ENDIF has no IF before it"]);
    // `ELSE` in column 0 is not seen either: nothing assembled.
    assert!(lines(" IF 0\n db 1\nELSE\n db 2\n ENDIF\n").is_empty());
}

#[test]
fn words_are_lower_or_upper_case_with_an_optional_dot() {
    // `.endif` ended a block: 01.
    assert_eq!(
        lines(" IF 1\n db 1\n .endif\n IF 0\n db 2\n ENDIF\n"),
        ["db 1"]
    );
    // `EndIf` is no word: refused as an instruction, and "[IF] No ENDIF".
    let run = assemble(" IF 1\n db 1\n EndIf\n");
    assert_eq!(run.lines, ["db 1", "EndIf"]);
    assert_eq!(run.problems, ["this IF has no ENDIF"]);
    let run = assemble(" IF 0\n db 1\n EndIf\n db 2\n");
    assert!(run.lines.is_empty());
    assert_eq!(run.problems, ["this IF has no ENDIF"]);
    // A comment may follow straight away: `ENDIF;c` gave 02.
    assert_eq!(lines(" IF 0\n db 1\n ENDIF;c\n db 2\n"), ["db 2"]);
}

#[test]
fn a_block_may_fit_on_one_line() {
    // `IF 1 : db 1 : ELSE : db 2 : ENDIF` gave 01.
    assert_eq!(lines(" IF 1 : db 1 : ELSE : db 2 : ENDIF\n"), ["db 1"]);
}

#[test]
fn badly_formed_blocks_are_refused() {
    // Two ELSEs: "[IF] one ELSE only expected", 01.
    let run = assemble(" IF 0\n ELSE\n db 1\n ELSE\n db 2\n ENDIF\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(run.problems, ["this ELSE is the second in its IF"]);
    // No ENDIF: "[IF] No ENDIF".
    assert_eq!(
        assemble(" IF 1\n db 1\n").problems,
        ["this IF has no ENDIF"]
    );
    // ENDIF and ELSE with no IF.
    assert_eq!(
        assemble(" db 1\n ENDIF\n").problems,
        ["this ENDIF has no IF before it"]
    );
    assert_eq!(
        assemble(" ELSE\n").problems,
        ["this ELSE has no IF before it"]
    );
    assert_eq!(
        assemble(" ELSEIF 1\n").problems,
        ["this ELSEIF has no IF before it"]
    );
}

#[test]
fn text_after_endif_is_refused_but_not_after_the_rest() {
    // `ENDIF junk` was refused at `junk`, running or skipped.
    for text in [" IF 1\n db 1\n ENDIF junk\n", " IF 0\n db 1\n ENDIF junk\n"] {
        assert_eq!(
            assemble(text).problems,
            ["unexpected text after the ENDIF of this IF"],
            "{text:?}"
        );
    }
    // After IF, ELSE and ELSEIF it was ignored.
    assert_eq!(lines(" IF 1 junk\n db 1\n ENDIF\n"), ["db 1"]);
    assert_eq!(lines(" IF 0\n db 1\n ELSE junk\n db 2\n ENDIF\n"), ["db 2"]);
    assert_eq!(lines(" IF 0\n ELSEIF 1 junk\n db 1\n ENDIF\n"), ["db 1"]);
    // A comment is no text: `ENDIF ; fine` gave 01.
    assert_eq!(lines(" IF 1\n db 1\n ENDIF ; fine\n"), ["db 1"]);
}

#[test]
fn end_stops_everything_even_inside_a_block() {
    // `IF 1`, `db 1`, `END`, `db 2` gave 01 with no complaint.
    assert_eq!(lines(" IF 1\n db 1\n END\n db 2\n"), ["db 1", "END"]);
    // In an included file it stops the file that included it too: 01.
    let run = run_files(
        &[
            ("main.asm", " include \"e.asm\"\n db 3\n"),
            ("e.asm", " db 1\n END\n db 2\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db 1", "END"]);
}

#[test]
fn after_end_a_macro_body_runs_with_no_blocks() {
    // Blocks open end without complaint, and the rest runs as plain lines:
    // "ELSE without IF", "ENDIF without IF", and 03 02.
    let run = assemble(" MACRO m\n IF 1\n END\n ELSE\n db 3\n ENDIF\n db 2\n ENDM\n m\n");
    assert_eq!(run.lines, ["END", "db 3", "db 2"]);
    assert_eq!(
        run.problems,
        [
            "this ELSE has no IF before it",
            "this ENDIF has no IF before it"
        ]
    );
    // An IF opens no block, so its branch runs: "ENDIF without IF", and
    // 04 02.
    let run = assemble(" MACRO m\n END\n IF 0\n db 4\n ENDIF\n db 2\n ENDM\n m\n");
    assert_eq!(run.lines, ["END", "db 4", "db 2"]);
    assert_eq!(run.problems, ["this ENDIF has no IF before it"]);
    // Its condition is still evaluated: "Syntax error: )", and 04.
    let run = assemble(" MACRO m\n END\n IF )\n db 4\n ENDM\n m\n");
    assert_eq!(run.lines, ["END", "db 4"]);
    assert_eq!(run.problems.len(), 1, "{:?}", run.problems);
    // A block open in a macro around the one that ran END ends too:
    // "ELSE without IF", "ENDIF without IF", and 05 06.
    let run = assemble(
        " MACRO m2\n END\n ENDM\n MACRO m1\n IF 1\n m2\n ELSE\n db 5\n ENDIF\n db 6\n \
         ENDM\n m1\n",
    );
    assert_eq!(run.lines, ["END", "db 5", "db 6"]);
    assert_eq!(run.problems.len(), 2, "{:?}", run.problems);
    // A Lua block reads nothing: "Unexpected end of lua script", "End of
    // lua script without script", and 04 05.
    let run = assemble(" MACRO m\n END\n LUA\n db 4\n ENDLUA\n db 5\n ENDM\n m\n");
    assert_eq!(run.lines, ["END", "db 4", "ENDLUA", "db 5"]);
    assert_eq!(run.unsupported.len(), 1, "{:?}", run.unsupported);
}

#[test]
fn ifdef_asks_the_defines() {
    // gave 01 04.
    let text = " DEFINE X\n IFDEF X\n db 1\n ENDIF\n IFNDEF X\n db 2\n ENDIF\n IFDEF Y\n db 3\n ELSE\n db 4\n ENDIF\n";
    assert_eq!(lines(text), ["db 1", "db 4"]);
    // The counter and line are defines too: 01 02.
    assert_eq!(
        lines(" IFDEF __COUNTER__\n db 1\n ENDIF\n IFDEF __LINE__\n db 2\n ENDIF\n"),
        ["db 1", "db 2"]
    );
    // Text after the name is ignored: 01.
    assert_eq!(lines(" DEFINE X\n IFDEF X junk\n db 1\n ENDIF\n"), ["db 1"]);
    assert_eq!(
        assemble(" IFDEF\n ENDIF\n").problems[0],
        "IFDEF needs a name"
    );
}

#[test]
fn ifused_asks_the_host() {
    let mut host = TestHost {
        used: vec!["lbl".to_owned()],
        ..TestHost::default()
    };
    let text = " IFUSED lbl\n db 1\n ENDIF\n IFNUSED lbl\n db 2\n ENDIF\n";
    let run = run_files(&[("main.asm", text)], &mut host);
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(host.asked, vec![Some("lbl".to_owned()); 2]);
    for (text, problem) in [
        (
            " IFUSED\n ENDIF\n",
            "[IFUSED/IFNUSED] no label defined ahead",
        ),
        (
            " IFUSED 5\n ENDIF\n",
            "Invalid character at start of labelname: 5",
        ),
        (
            " IFUSED !\n ENDIF\n",
            "Invalid character at start of labelname: ",
        ),
    ] {
        let run = run_files(&[("main.asm", text)], &mut TestHost::default());
        assert_eq!(run.problems[0], problem, "{text}");
    }
    let run = run_files(
        &[("main.asm", " IFUSED a b\n ENDIF\n")],
        &mut TestHost::default(),
    );
    assert_eq!(run.problems[0], "IFUSED takes one label");
}

#[test]
fn ifused_asks_by_the_full_name() {
    // The last label is any but a `DEFL`, a local one or a macro's too.
    let text = " MODULE M\nmain:\n.loc:\n IFUSED\n ENDIF\n IFUSED .loc\n ENDIF\n IFUSED main\n \
                ENDIF\n IFUSED @main\n ENDIF\n ENDMODULE\nv = 1\n IFUSED\n ENDIF\nmac MACRO\n \
                ENDM\n IFUSED\n ENDIF\nx: IFUSED\n ENDIF\n";
    let mut host = TestHost::default();
    run_files(&[("main.asm", text)], &mut host);
    let asked: Vec<_> = host.asked.iter().flatten().map(String::as_str).collect();
    assert_eq!(
        asked,
        [
            "M.main.loc",
            "M.main.loc",
            "M.main",
            "main",
            "M.main.loc",
            "mac",
            "x"
        ]
    );
}

#[test]
fn a_label_reaches_the_host_before_its_condition() {
    // `x: IF 1` defined x: 01 00 00. The host sees the label line, then the
    // condition is evaluated, so it may use the label.
    let mut runner = Runner::new(
        "main.asm",
        "x: IF x\n db 1\n ENDIF\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let mut host = TestHost {
        values: HashMap::from([("x".to_owned(), 1)]),
        ..TestHost::default()
    };
    let label = runner.next_line(&mut host).expect("the label line");
    assert!(label.label_only());
    assert_eq!(host.evaluated, 0);
    let line = runner.next_line(&mut host).expect("the branch");
    assert_eq!(line.line().syntax().text().trim(), "db 1");
    assert_eq!(host.evaluated, 1);
    assert!(runner.next_line(&mut host).is_none());
    assert!(runner.diagnostics().is_empty());
}

#[test]
fn a_condition_the_host_cannot_evaluate_opens_no_block() {
    let run = assemble(" IF later\n db 1\n ENDIF\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(
        run.problems,
        ["no value for `later`", "this ENDIF has no IF before it"]
    );
    assert_eq!(
        assemble(" IF\n ENDIF\n").problems[0],
        "this condition is not an expression"
    );
}

#[test]
fn lua_blocks_are_skipped() {
    // In a skipped branch, `ENDIF` inside `LUA` ... `ENDLUA` is not seen:
    // 02.
    assert_eq!(
        lines(" IF 0\n LUA\n ENDIF\n ENDLUA\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
    // A running one is not supported yet, and is skipped whole.
    let run = assemble(" LUA\n db 1\n ENDLUA\n db 2\n");
    assert_eq!(run.lines, ["db 2"]);
    assert_eq!(run.unsupported, ["Lua is not supported yet"]);
}

#[test]
fn define_and_undefine_change_what_is_substituted() {
    // `DEFINE X 5`, `db X` gave 05.
    assert_eq!(lines(" DEFINE X 5\n db X\n"), ["db 5"]);
    // An empty value: `db 1 X` gave 01.
    assert_eq!(lines(" DEFINE X\n db 1 X\n"), ["db 1"]);
    // One blank after the name is skipped, the rest kept.
    assert_eq!(lines(" DEFINE X  1\n db X\n"), ["db  1"]);
    // Defining twice was refused, but the value was replaced: 02.
    let run = assemble(" DEFINE X 1\n DEFINE X 2\n db X\n");
    assert_eq!(run.lines, ["db 2"]);
    assert_eq!(
        run.problems,
        ["`X` is already defined; its value is replaced"]
    );
    // DEFINE+ replaces quietly: 02.
    assert_eq!(lines(" DEFINE X 1\n DEFINE+ X 2\n db X\n"), ["db 2"]);
    // UNDEFINE removes one, and `*` all: 02 each time.
    assert_eq!(
        lines(" DEFINE X 1\n UNDEFINE X\n IFDEF X\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
    assert_eq!(
        lines(" DEFINE Y 2\n UNDEFINE *\n IFDEF Y\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
    // A name that is not defined only warns: 01.
    assert_eq!(lines(" UNDEFINE Y\n db 1\n"), ["db 1"]);
    // Text after UNDEFINE's name was refused.
    assert_eq!(
        assemble(" DEFINE X 1\n UNDEFINE X junk\n").problems,
        ["unexpected text after UNDEFINE"]
    );
    assert_eq!(
        assemble(" UNDEFINE\n").problems,
        ["UNDEFINE needs a name, or `*` for all"]
    );
    // A bad name: "[DEFINE] Illegal <id>".
    assert_eq!(assemble(" DEFINE 1X 2\n").problems, ["DEFINE needs a name"]);
    // A label on the line still reaches the host: 03 00 00.
    assert_eq!(
        lines("lbl DEFINE X 3\n db X\n"),
        ["label: lbl DEFINE X 3", "db 3"]
    );
}

#[test]
fn a_comment_trims_a_defines_trailing_spaces() {
    assert_eq!(lines(" DEFINE X 1   ; c\n db X,2\n"), ["db 1,2"]);
    assert_eq!(lines(" DEFINE X 1   \n db X,2\n"), ["db 1   ,2"]);
}

#[test]
fn only_sjasmpluss_profile_runs() {
    let runner = Runner::new(
        "main.asm",
        " nop\n",
        Vec::new(),
        |_: &str| None,
        Profile::PASMONEXT_0_1_3,
        Defines::default(),
    );
    assert_eq!(
        runner.err(),
        Some(ParseError::Unsupported {
            tool: "PasmoNext",
            version: "0.1.3"
        })
    );
}

#[test]
fn a_caller_defines_text_as_d_does() {
    // `-DX=5 -DFLAG` with `db X` and `IFDEF FLAG`, `db 1`: 05 01.
    let mut defines = Defines::predefined(3, 0, 0);
    defines.define("X", "5");
    defines.define("FLAG", "1");
    let mut host = TestHost::default();
    let mut runner = Runner::new(
        "main.asm",
        " db X\n IFDEF FLAG\n db 1\n ENDIF\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        defines,
    )
    .expect("a SjASMPlus profile");
    let mut lines = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        lines.push(line.line().syntax().text().trim().to_owned());
    }
    assert_eq!(lines, ["db 5", "db 1"]);
    let evaluated = Evaluated::new(-1, true);
    assert_eq!((evaluated.value(), evaluated.forward()), (-1, true));
}

#[test]
fn predefined_names_have_sjasmpluss_values() {
    // `dd __SJASMPLUS__` gave 00 18 01 00, `db __VERSION__` the text
    // `1.24.0`, and `db __PASS__, _RELEASE, __INCLUDE_LEVEL__, _SJASMPLUS`
    // 03 00 00 01 in the last pass.
    assert_eq!(
        lines(
            " dd __SJASMPLUS__\n db __VERSION__\n db __PASS__, _RELEASE, __INCLUDE_LEVEL__, _SJASMPLUS\n"
        ),
        ["dd 0x00011800", "db \"1.24.0\"", "db 3, 0, 0, 1"]
    );
    // `__FILE__` is the bare file name: it was read as the label `p.asm`.
    let run = run_files(
        &[
            (
                "main.asm",
                " db __FILE__, __INCLUDE_LEVEL__\n include \"a.asm\"\n db __FILE__, __BASE_FILE__\n",
            ),
            ("a.asm", " db __FILE__, __INCLUDE_LEVEL__, __BASE_FILE__\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(
        run.lines,
        [
            "db main.asm, 0",
            "db a.asm, 1, main.asm",
            "db main.asm, main.asm"
        ]
    );
    // An included file is named without its folder too: `e/i.asm` was `i.asm`.
    let run = run_files(
        &[
            ("main.asm", " include \"e/i.asm\"\n"),
            ("e/i.asm", " db __FILE__\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db i.asm"]);
    assert_eq!(lines(" nop\n db __LINE__\n"), ["nop", "db 2"]);
}

#[test]
fn includes_run_where_they_are() {
    let run = run_files(
        &[
            ("main.asm", "lbl include \"a.asm\" : db 2\n db 3\n"),
            ("a.asm", " db 1\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(
        run.lines,
        ["label: lbl include \"a.asm\"", "db 1", "db 2", "db 3"]
    );
    // Text after the name was refused: `Unexpected: ".asm"`.
    let run = run_files(
        &[("main.asm", " include \"a\"\".asm\"\n"), ("a", " db 1\n")],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(run.problems, ["unexpected text after the file name"]);
    assert_eq!(
        assemble(" include \"a.asm\n").problems,
        ["the file name has no closing \""]
    );
    assert_eq!(
        assemble(" include \"nope.asm\"\n").problems,
        ["`nope.asm` was not found"]
    );
}

#[test]
fn a_block_must_end_in_its_own_file() {
    let run = run_files(
        &[
            ("main.asm", " include \"a.asm\"\n db 2\n ENDIF\n"),
            ("a.asm", " IF 1\n db 1\n"),
        ],
        &mut TestHost::default(),
    );
    assert_eq!(run.lines, ["db 1", "db 2"]);
    assert_eq!(
        run.problems,
        ["this IF has no ENDIF", "this ENDIF has no IF before it"]
    );
}

#[test]
fn a_colon_the_reader_did_not_split_at_is_refused() {
    // `db"a ":nop` was refused at `:nop`: SjASMPlus's reader takes the
    // second `"` as opening a string.
    let run = assemble(" db\"a \":nop\n");
    assert_eq!(run.problems.len(), 1, "{:?}", run.problems);
    assert!(run.problems[0].starts_with("unexpected text"));
}

#[test]
fn comments_carry_across_substituted_lines() {
    // `db 5 /* open`, then `*/ db 6`, gave 05 06.
    assert_eq!(lines(" db 5 /* open\n */ db 6\n"), ["db 5", "db 6"]);
    // A comment opened on a skipped line is never open for substitution:
    // `*/ db 2` was refused.
    let run = assemble(" IF 0\n /* open\n ENDIF\n db 1\n */ db 2\n");
    assert_eq!(run.lines, ["db 1", "*/ db 2"]);
}

#[test]
fn unfinished_steps_are_reported() {
    assert_eq!(
        assemble(" includelua \"x.lua\"\n").unsupported,
        ["Lua is not supported yet"]
    );
}

#[test]
fn a_size_tag_only_separates_statements() {
    // Each measured on SjASMPlus 1.24.0.
    for source in [
        " db 1 :: db 2\n",
        " db 1::db 2\n",
        " db 1 ::: db 2\n",
        " db 1 :.: db 2\n",
        " :: db 1 ::\n db 2\n",
        " IF 1 :: db 1 :: ENDIF :: db 2\n",
        " IF 0 :: db 9 :: ELSE :: db 1 :: ENDIF\n db 2\n",
        " MACRO m :: db 1 :: ENDM\n m :: db 2\n",
        " MACRO m\n db 1 :: db 2\n ENDM\n m\n",
    ] {
        let run = assemble(source);
        assert!(
            run.unsupported.is_empty(),
            "{source:?}: {:?}",
            run.unsupported
        );
        assert_eq!(run.lines, ["db 1", "db 2"], "{source:?}");
    }
    assert_eq!(
        assemble(" REPT 2 :: db 1 :: ENDR\n").lines,
        ["db 1", "db 1"]
    );
}

#[test]
fn a_line_too_long_stops_the_run() {
    // A line of 2046 characters: "Line too long", which is fatal.
    let text = format!(" nop ;{}\n db 1\n", "x".repeat(2040));
    let run = assemble(&text);
    assert!(run.lines.is_empty());
    assert_eq!(run.problems, ["the line is longer than 2045 characters"]);
}

#[test]
fn every_line_traces_through_its_substitution() {
    let mut runner = Runner::new(
        "main.asm",
        " DEFINE X 5\n db X\n",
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
    assert_eq!(
        provenance.trace(at),
        Some(Span::new(
            TextId::File(FileId::new(0)),
            TextRange::new(TextSize::new(10), TextSize::new(11)).expect("ordered")
        ))
    );
    assert_eq!(provenance.sites(at).len(), 1);
    assert!(runner.defines().get("X").is_some());
}

#[test]
fn a_structure_instance_reads_on_while_a_brace_is_open() {
    // `a Hitbox { $11, $22, ; x0, x1` then ` $33, $44 } ; y0, y1` filled
    // all four bytes, from Asm198x's verdict corpus.
    let text = " STRUCT S\nx BYTE 0\ny BYTE 0\n ENDS\na S { 1, ; one\n\n 2 }\n nop\n";
    let run = assemble(text);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    // The members are the structure's, and only `ENDS` is handed over.
    assert_eq!(run.lines[..2], ["ENDS", "a S { 1, \n\n 2 }"]);
    assert_eq!(run.lines.last().map(String::as_str), Some("nop"));
    // A brace inside a string does not count, even after an escaped quote.
    assert_eq!(
        lines(" STRUCT S\nx BYTE 0\n ENDS\na S { \"{\" }\n nop\n")[1],
        "a S { \"{\" }"
    );
    assert_eq!(
        lines(" STRUCT S\nx BYTE 0\n ENDS\na S { \"\\\"{\" }\n nop\n")[1..],
        ["a S { \"\\\"{\" }", "nop"]
    );
    // Reading stops at the end of the file.
    let run = assemble(" STRUCT S\nx BYTE 0\n ENDS\na S { 1,\n");
    assert_eq!(run.lines.len(), 2);
    // A brace outside a structure instance reads no further, and a memory
    // read left open is refused.
    let run = assemble(" db {1\n nop\n");
    assert_eq!(run.lines, ["db {1", "nop"]);
    assert_eq!(run.problems, ["expected `}`"]);
}

#[test]
fn a_broken_condition_is_reported_where_it_breaks() {
    // "[IF/IFN] Syntax error", and no block was opened.
    let run = assemble(" IF 1+\n db 1\n ENDIF\n");
    assert_eq!(run.lines, ["db 1"]);
    assert_eq!(
        run.problems,
        ["expected a value", "this ENDIF has no IF before it"]
    );
}

#[test]
fn an_else_inside_a_skipped_block_belongs_to_it() {
    assert_eq!(
        lines(" IF 0\n IF 1\n ELSE\n ENDIF\n db 1\n ENDIF\n db 2\n"),
        ["db 2"]
    );
}

#[test]
fn line_numbers_count_paired_line_endings_once() {
    assert_eq!(
        lines(" nop\n\r db __LINE__\r\n db __LINE__\r db __LINE__\n"),
        ["nop", "db 2", "db 3", "db 4"]
    );
}

mod dot;
mod locate;
mod lua;
mod macros;
mod repeats;
mod warnings;
