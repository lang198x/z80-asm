//! `LUA` blocks handed to a host that runs Lua, and the lines its script
//! gives back, against what SjASMPlus 1.24.0 did with each.
//!
//! The host here stands in for a Lua interpreter with a script language of
//! its own, one call per line: `pc TEXT` and `pl TEXT` give a line, as
//! `_pc` and `_pl` do; `def NAME VALUE` sets a define; `get NAME` and
//! `arg NAME` read a define or a macro argument into the lines it records,
//! as `calc TEXT`, `val NAME` and `lab NAME` do an expression's value, a
//! label's value and the full name of a label to define.

use super::*;

/// What a run gave: each line handed over, with a `LUA` block as
/// `lua PASS: SCRIPT` and each line its script gave as `> TEXT`.
struct LuaRun {
    lines: Vec<String>,
    blocks: Vec<LuaBlock>,
    problems: Vec<String>,
    unsupported: Vec<String>,
}

/// The test host, saying it runs Lua.
#[derive(Default)]
struct LuaHost(TestHost);

impl Host for LuaHost {
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String> {
        self.0.evaluate(expr)
    }

    fn evaluate_condition(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.0.evaluate_condition(expr)
    }

    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.0.evaluate_repeat(expr)
    }

    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String> {
        self.0.set_index(name, value)
    }

    fn is_used(&mut self, name: Option<&str>) -> bool {
        self.0.is_used(name)
    }

    fn runs_lua(&self) -> bool {
        true
    }
}

fn shown(line: &ActiveLine) -> String {
    let text = line.line().syntax().text().trim().to_owned();
    if line.label_only() {
        format!("label: {text}")
    } else {
        text
    }
}

fn run_lua(text: &str) -> LuaRun {
    run_lua_with(text, &[], &[])
}

/// As [`run_lua`], with `files` to include and `values` for labels.
fn run_lua_with(text: &str, files: &[(&str, &str)], values: &[(&str, i64)]) -> LuaRun {
    let mut host = LuaHost::default();
    for (name, value) in values {
        host.0.values.insert((*name).to_owned(), *value);
    }
    let mut runner = Runner::new(
        "main.asm",
        text,
        Vec::new(),
        |path: &str| {
            files
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, text)| (*text).to_owned())
        },
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let mut lines = Vec::new();
    let mut blocks = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        let Some(block) = line.lua().cloned() else {
            lines.push(shown(&line));
            continue;
        };
        lines.push(format!("lua {:?}", block.pass()));
        for call in block.script().lines().map(str::trim) {
            let (word, rest) = call.split_once(' ').unwrap_or((call, ""));
            match word {
                "pc" => runner.inject(&block, &format!(" {rest}")),
                "pl" => runner.inject(&block, rest),
                "def" => {
                    let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                    runner.set_define(name, value);
                    continue;
                }
                "get" => {
                    lines.push(format!("= {:?}", runner.read_define(&block, rest)));
                    continue;
                }
                "arg" => {
                    lines.push(format!("= {:?}", runner.argument_text(rest)));
                    continue;
                }
                "calc" => {
                    let value = runner.calculate(&block, rest, &mut host);
                    lines.push(format!("= {value:?}"));
                    continue;
                }
                "val" => {
                    lines.push(format!("= {:?}", runner.label_value(rest, &mut host)));
                    continue;
                }
                "lab" => {
                    lines.push(format!("= {:?}", runner.name_label(rest)));
                    continue;
                }
                _ => continue,
            }
            while let Some(given) = runner.next_line(&mut host) {
                lines.push(format!("> {}", shown(&given)));
            }
        }
        blocks.push(block);
    }
    let diagnostics = runner.diagnostics();
    let pick = |kind: DiagnosticKind| {
        diagnostics
            .iter()
            .filter(|(_, d)| d.kind() == kind)
            .map(|(_, d)| d.message().to_owned())
            .collect()
    };
    LuaRun {
        lines,
        blocks,
        problems: pick(DiagnosticKind::Invalid),
        unsupported: pick(DiagnosticKind::Unsupported),
    }
}

#[test]
fn a_block_is_handed_over_with_its_script_and_passes() {
    let run = run_lua(" nop\nhere: lua allpass\n x = 1\n  y = 2\n endlua\n halt\n");
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(
        run.lines,
        ["nop", "label: here: lua allpass", "lua AllPasses", "halt"]
    );
    let [block] = &run.blocks[..] else {
        panic!("{:?}", run.blocks);
    };
    assert_eq!(block.script(), " x = 1\n  y = 2\n");
    assert_eq!(block.first_line(), 3);
    assert!(!block.machine_code_acknowledged());
    // The word after `LUA`, in capitals or lower case, and `PASS3` when
    // there is none.
    for (word, pass) in [
        ("", LuaPass::Pass3),
        (" pass1", LuaPass::Pass1),
        (" PASS2", LuaPass::Pass2),
        (" pass3", LuaPass::Pass3),
        (" ALLPASS ; c", LuaPass::AllPasses),
    ] {
        let run = run_lua(&format!(" lua{word}\n endlua\n"));
        assert!(run.problems.is_empty(), "{word}: {:?}", run.problems);
        assert_eq!(run.blocks[0].pass(), pass, "{word}");
    }
    assert!(LuaPass::Pass3.runs_in(3) && !LuaPass::Pass3.runs_in(2));
    assert!(LuaPass::Pass1.runs_in(1) && LuaPass::Pass2.runs_in(2));
    assert!((1..=3).all(|pass| LuaPass::AllPasses.runs_in(pass)));
}

#[test]
fn defines_are_not_substituted_in_a_script() {
    let run = run_lua(" define x 7\n lua allpass\n print(x)\n endlua\n");
    assert_eq!(run.blocks[0].script(), " print(x)\n");
}

#[test]
fn a_bad_pass_word_is_an_error_and_the_block_runs_last() {
    // `lua AllPass` and `lua pass4` gave "[LUA] Syntax error: AllPass" and
    // then the luamc warning: the block still ran, in the last pass.
    for word in ["AllPass", "pass4"] {
        let run = run_lua(&format!(" lua {word}\n pc nop\n endlua\n"));
        assert_eq!(run.problems, [format!("[LUA] Syntax error: {word}")]);
        assert_eq!(run.blocks[0].pass(), LuaPass::Pass3);
    }
}

#[test]
fn a_block_must_end_and_nothing_may_follow_endlua() {
    let run = run_lua(" lua allpass\n pc nop\n");
    assert_eq!(run.problems, ["[LUA] Unexpected end of lua script"]);
    assert!(run.blocks.is_empty());
    let run = run_lua(" lua allpass\n endlua nop\n");
    assert_eq!(run.problems, ["Unexpected: nop"]);
    assert!(run_lua(" lua allpass\n endlua // c\n").problems.is_empty());
    let run = run_lua(" lua allpass x = 1\n endlua\n");
    assert_eq!(run.unsupported.len(), 1, "{:?}", run.unsupported);
}

#[test]
fn luamc_ok_on_either_line_acknowledges_machine_code() {
    for text in [
        " lua pass3 ; luamc-ok\n endlua\n",
        " lua pass3\n endlua ; luamc-ok\n",
    ] {
        assert!(
            run_lua(text).blocks[0].machine_code_acknowledged(),
            "{text}"
        );
    }
    // In the script, it is Lua's, not a comment of SjASMPlus's.
    let run = run_lua(" lua pass3\n x = 1 -- luamc-ok\n endlua\n");
    assert!(!run.blocks[0].machine_code_acknowledged());
}

#[test]
fn a_block_in_a_skipped_branch_is_not_handed_over() {
    // `if 0` around a block that emits `nop`, then `db 1`, gave 01.
    let run = run_lua(" if 0\n lua allpass\n if x then\n end\n endlua\n endif\n db 1\n");
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(run.lines, ["db 1"]);
}

#[test]
fn a_host_that_does_not_run_lua_is_told_it_is_not_supported() {
    let run = assemble(" lua allpass\n _pc(\"nop\")\n endlua\n db 1\n");
    assert_eq!(run.unsupported, ["Lua is not supported yet"]);
    assert_eq!(run.lines, ["db 1"]);
}

#[test]
fn a_given_line_runs_at_once_with_defines_and_macros() {
    // `_pc("db V")` with `define V 7` gave 07; `_pc("m 3")` running
    // `macro m x` / `db x` gave 03.
    let run = run_lua(
        " define V 7\n macro m x\n db x\n endm\n lua allpass\n pc db V\n pc m 3\n endlua\n nop\n",
    );
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(run.lines, ["lua AllPasses", "> db 7", "> db 3", "nop"]);
    // `_pl("lab: db 1")` gave the label.
    let run = run_lua(" lua allpass\n pl lab: db 1\n endlua\n");
    assert_eq!(run.lines, ["lua AllPasses", "> lab: db 1"]);
}

#[test]
fn a_given_line_cannot_open_a_block_for_later_lines() {
    // `_pc("if 1")`, `_pc("db 1")`, `_pc("endif")` gave "[IF] No ENDIF" and
    // "ENDIF without IF"; `_pc("dup 2")` "missing EDUP/ENDR".
    let run = run_lua(" lua allpass\n pc if 1\n pc db 1\n pc endif\n endlua\n nop\n");
    assert_eq!(run.problems.len(), 2, "{:?}", run.problems);
    assert_eq!(run.lines, ["lua AllPasses", "> db 1", "nop"]);
    let run = run_lua(" lua allpass\n pc dup 2\n pc db 1\n endlua\n nop\n");
    assert_eq!(run.problems.len(), 1, "{:?}", run.problems);
    assert_eq!(run.lines, ["lua AllPasses", "> db 1", "nop"]);
}

#[test]
fn a_script_reads_the_line_of_its_endlua_and_counts() {
    // Measured: `__LINE__` is the `ENDLUA` line however far above it is
    // read, and each read of `__COUNTER__` counts, a line's own included.
    let run = run_lua(
        " db __COUNTER__\n lua allpass\nget __LINE__\nget __COUNTER__\nget __COUNTER__\n endlua\n \
         db __COUNTER__, __LINE__\n",
    );
    assert_eq!(
        run.lines,
        [
            "db 0",
            "lua AllPasses",
            "= Some(\"6\")",
            "= Some(\"1\")",
            "= Some(\"2\")",
            "db 3, 7"
        ]
    );
}

#[test]
fn a_script_reads_and_sets_defines_and_macro_arguments() {
    let run = run_lua(
        " define FOO abcd\n macro m FOO\n lua allpass\n arg FOO\n get FOO\n arg BAR\n def BAR 5\n endlua\n endm\n m arg1\n db BAR\n",
    );
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(
        run.lines,
        [
            "lua AllPasses",
            "= Some(\"arg1\")",
            "= Some(\"abcd\")",
            "= None",
            "db 5"
        ]
    );
    let outside = run_lua(" lua allpass\n arg FOO\n get NONE\n endlua\n");
    assert_eq!(outside.lines, ["lua AllPasses", "= None", "= None"]);
}

#[test]
fn blocks_run_in_macros_and_repeats() {
    let run = run_lua(" dup 2\n lua allpass\n pc nop\n endlua\n edup\n");
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(
        run.lines,
        ["lua AllPasses", "> nop", "lua AllPasses", "> nop"]
    );
}

#[test]
fn a_script_is_read_in_whole_lines() {
    // `local s = "ab"; _pc("db " .. s:len())` gave 02 in a file, a macro
    // and a `DUP`: the `;` and `:` are Lua's. `/* x */` reached Lua too,
    // which refused it, and `ENDLUA` still ended the block.
    let line = " local s = \"ab\"; x = s:len() // 1";
    for text in [
        format!(" lua allpass\n{line}\n endlua\n"),
        format!(" macro m\n lua allpass\n{line}\n endlua\n endm\n m\n"),
        format!(" dup 1\n lua allpass\n{line}\n endlua\n edup\n"),
    ] {
        let run = run_lua(&text);
        assert!(run.problems.is_empty(), "{text}: {:?}", run.problems);
        assert_eq!(run.blocks[0].script(), format!("{line}\n"), "{text}");
    }
    let run = run_lua(" lua allpass\n x = 1 /* y\n endlua\n nop\n");
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    assert_eq!(run.blocks[0].script(), " x = 1 /* y\n");
    assert_eq!(run.lines, ["lua AllPasses", "nop"]);
}

#[test]
fn the_module_is_read_as_the_runner_is_in_it() {
    let mut runner = Runner::new(
        "main.asm",
        " module a\n module b\n nop\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    assert_eq!(runner.module(), "");
    let mut host = LuaHost::default();
    while let Some(line) = runner.next_line(&mut host) {
        if line.line().syntax().text().trim() == "nop" {
            assert_eq!(runner.module(), "a.b");
        }
    }
}

#[test]
fn includelua_hands_a_file_over_to_run_in_the_first_pass() {
    // Measured on SjASMPlus 1.24.0: the name is read as `INCLUDE` reads one,
    // whatever follows it is ignored, and the script runs in pass 1 only,
    // never with the luamc warning.
    let files = [("sub/a.lua", "\u{feff}pc nop\n"), ("a.lua", "x")];
    for name in [
        "\"sub/a.lua\"",
        "sub/a.lua",
        "<sub/a.lua>",
        "\"sub/a.lua\" junk",
    ] {
        let run = run_lua_with(&format!("here: includelua {name}\n halt\n"), &files, &[]);
        assert!(run.problems.is_empty(), "{name}: {:?}", run.problems);
        let [block] = run.blocks.as_slice() else {
            panic!("{name}: one block");
        };
        assert_eq!(block.pass(), LuaPass::Pass1);
        assert_eq!(block.path(), Some("sub/a.lua"));
        assert_eq!((block.script(), block.first_line()), ("pc nop\n", 1));
        assert!(block.machine_code_acknowledged());
        assert_eq!(run.lines.last().map(String::as_str), Some("halt"));
    }
    assert_eq!(run_lua(" lua\n endlua\n").blocks[0].path(), None);
}

#[test]
fn includelua_looks_beside_the_file_it_is_in() {
    let files = [
        ("sub/m.asm", " includelua \"a.lua\"\n"),
        ("sub/a.lua", "sub"),
        ("a.lua", "root"),
    ];
    let run = run_lua_with(" include \"sub/m.asm\"\n", &files, &[]);
    assert_eq!(run.blocks[0].script(), "sub");
}

#[test]
fn includelua_needs_its_file_unless_it_is_skipped() {
    for (text, shown) in [
        (" includelua \"no.lua\"\n", "no.lua"),
        (" includelua\n", ""),
    ] {
        assert_eq!(
            run_lua(text).problems,
            [format!("[INCLUDELUA] File doesn't exist: {shown}")]
        );
    }
    assert!(
        run_lua(" if 0\n includelua \"no.lua\"\n endif\n")
            .problems
            .is_empty()
    );
    assert_eq!(run_lua(" includelua \"no.lua\n").problems.len(), 1);
    let warned = run_lua_with(" includelua \"sub\\a.lua\"\n", &[("sub/a.lua", "")], &[]);
    assert_eq!(warned.blocks[0].path(), Some("sub/a.lua"));
}

#[test]
fn a_script_calculates_with_defines_and_macro_arguments() {
    let run = run_lua_with(
        " define V 7\n macro m x\n lua allpass\n calc V\n calc x\n calc 1 2\n calc\n endlua\n endm\n m 4\n",
        &[],
        &[],
    );
    assert_eq!(
        run.lines,
        [
            "lua AllPasses",
            "= Ok(7)",
            "= Ok(4)",
            "= Err(\"`1 2` is not one expression\")",
            "= Err(\"`` is not one expression\")",
        ]
    );
}

#[test]
fn a_script_reads_and_names_labels_as_lines_do() {
    // No define is substituted in a label's name.
    let run = run_lua_with(
        " module a\n define foo 5\n lua allpass\n val foo\n val 1x\n lab foo\n lab .l\n lab @g\n lab 1x\n lab .m\n endlua\n",
        &[],
        &[("foo", 9)],
    );
    assert_eq!(
        run.lines[2..],
        [
            "= Ok(9)",
            "= Err(\"Invalid character at start of labelname: 1x\")",
            "= Ok(\"a.foo\")",
            "= Ok(\"a.foo.l\")",
            "= Ok(\"g\")",
            "= Err(\"Invalid character at start of labelname: 1x\")",
            "= Ok(\"g.m\")",
        ]
    );
}

#[test]
fn a_line_break_in_an_injected_line_is_a_blank() {
    // `_pc('nop\n halt')` gave "Unexpected: halt".
    let mut host = LuaHost::default();
    let mut runner = Runner::new(
        "main.asm",
        " lua\n endlua\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let line = runner.next_line(&mut host).expect("the block");
    let block = line.lua().expect("a block").clone();
    runner.inject(&block, " db 1\n halt");
    let given = runner.next_line(&mut host).expect("one line");
    assert_eq!(given.line().syntax().text(), " db 1  halt");
    assert!(runner.next_line(&mut host).is_none());
}

#[test]
fn endlua_is_placed_where_it_is_written_in_a_macro() {
    // The luamc warning was given at line 4, not at the call.
    let text = " macro m\n lua\n x = 1\n endlua\n endm\n m\n lua\n endlua\n";
    let mut host = LuaHost::default();
    let mut runner = Runner::new(
        "main.asm",
        text,
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let mut ends = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        let end = line.lua().expect("only blocks").end();
        ends.push(runner.locate(end).expect("a place").line);
    }
    assert_eq!(ends, [4, 8]);
}
