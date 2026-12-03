//! The SjASMPlus runner against SjASMPlus 1.24.0's own listings.
//!
//! `tests/data/sjasmplus/` holds every source Asm198x's verdicts record
//! SjASMPlus 1.24.0 accepting, apart from the curriculum programs of defunct
//! courses, each beside the listing and symbol table SjASMPlus wrote for it.
//! `scripts/record-sjasmplus-listings.py` records them, and checks each
//! reproduces its verdict.
//!
//! For each source, the lines the runner hands over must be, in order, the
//! lines the listing shows SjASMPlus ran in its final pass, apart from those
//! the runner keeps to itself: conditionals, defines, macro definitions and
//! calls, repeats, includes, Lua, `OPT`, and a structure's `STRUCT` line
//! and members, of which it hands over only the `ENDS`. Lines are compared as text, with
//! comments dropped and blanks squeezed, and by line number where the
//! listing gives the line's own. This shows the runner takes SjASMPlus's
//! branches, runs the same macro calls and repeat passes, and substitutes
//! each line to the same text. It does not show bytes or label values,
//! which are Asm198x's byte gate.
//!
//! The host evaluates conditions and counts from the final values in the
//! symbol table. One it cannot evaluate fails the test rather than being
//! guessed.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lang198x_z80_asm::Profile;
use lang198x_z80_asm::ast::{Expr, View};
use lang198x_z80_asm::expand::sjasmplus::{Defines, Evaluated, Host, Runner};
use lang198x_z80_asm::syntax::{Provenance, Span, TextId, TextRange, TextSize};

/// How many sources of each suite and outcome there must be. Recording
/// fewer fails the test, so leaving sources out is a change made here.
const COUNTS: [(&str, usize); 4] = [
    ("curriculum/digest", 22),
    ("form/bytes", 829),
    ("fuzz/bytes", 200),
    ("probe/bytes", 170),
];

/// The words of lines the runner runs itself rather than handing over.
const KEPT: [&str; 28] = [
    "if",
    "ifn",
    "ifdef",
    "ifndef",
    "ifused",
    "ifnused",
    "else",
    "elseif",
    "endif",
    "define",
    "define+",
    "undefine",
    "defarray",
    "defarray+",
    "include",
    "includelua",
    "macro",
    "endm",
    "dup",
    "rept",
    "while",
    "edup",
    "endr",
    "endw",
    "lua",
    "endlua",
    "struct",
    "opt",
];

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sjasmplus")
}

/// A case from `cases.tsv`.
struct Case {
    file: String,
    suite: String,
    cpu: String,
    outcome: String,
}

fn cases() -> Vec<Case> {
    let text = std::fs::read_to_string(data().join("cases.tsv")).expect("cases.tsv");
    text.lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            Case {
                file: fields[0].to_owned(),
                suite: fields[1].to_owned(),
                cpu: fields[2].to_owned(),
                outcome: fields[3].to_owned(),
            }
        })
        .collect()
}

/// A line of a listing that ran.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    /// The line number SjASMPlus gives it.
    line: u32,
    /// Whether a macro, repeat or dot repeater brought it in: `>`.
    brought: bool,
    text: String,
}

/// The lines of `listing` that ran and say something, with their text
/// normalised. A line marked `~` did not run; neither did a structure's
/// members, which the runner reads itself. A continuation of a long data
/// line, or a line with only a comment, says nothing. SjASMPlus's
/// messages, such as `t.asm(1): warning: ...`, are not lines.
fn listed(listing: &str) -> Vec<Listed> {
    let mut lines = Vec::new();
    let mut in_struct = false;
    for row in listing.lines() {
        if row.starts_with('#') || row.is_empty() {
            continue;
        }
        let digits = row.trim_start();
        let number: String = digits.chars().take_while(char::is_ascii_digit).collect();
        let after = &digits[number.len()..];
        if number.is_empty() || !after.starts_with([' ', '+']) {
            assert!(row.contains("): "), "an unexpected listing line: {row:?}");
            continue;
        }
        let line = number.parse().expect("a line number");
        let after = after.trim_start_matches('+').trim_start();
        // The address and a blank, four columns of bytes, a blank, the mark
        // in column 13 after the address, then the source as SjASMPlus
        // substituted it. A line that did not run has `~` instead of bytes.
        let rest = after.get(4..).unwrap_or("");
        let text = normalise(rest.get(14..).unwrap_or(""));
        let skipped = rest.as_bytes().get(1) == Some(&b'~');
        if in_struct {
            in_struct = !starts_with_word(&text, "ends");
            if in_struct {
                continue;
            }
        } else if skipped {
            continue;
        } else if starts_with_word(&text, "struct") {
            in_struct = true;
        }
        let brought = rest.as_bytes().get(13) == Some(&b'>');
        if !text.is_empty() {
            lines.push(Listed {
                line,
                brought,
                text,
            });
        }
    }
    lines
}

/// Whether `word` is the first word of `text`, or the second after a label,
/// in either case and with an optional `.`.
fn starts_with_word(text: &str, word: &str) -> bool {
    text.split([' ', ':'])
        .filter(|w| !w.is_empty())
        .take(2)
        .any(|w| w.strip_prefix('.').unwrap_or(w).eq_ignore_ascii_case(word))
}

/// `text` with any comment dropped and runs of blanks squeezed to one space.
fn normalise(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut after_non_alnum = true;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b';' || (c == b'/' && bytes.get(i + 1) == Some(&b'/')) {
            break;
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            match text[i + 2..].find("*/") {
                Some(end) => {
                    i += end + 4;
                    out.push(' ');
                    continue;
                }
                None => break,
            }
        }
        let quoted = after_non_alnum && (c == b'"' || c == b'\'');
        after_non_alnum = !c.is_ascii_alphanumeric();
        if quoted {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                i += 1 + usize::from(c == b'"' && bytes[i] == b'\\');
            }
            i = (i + 1).min(bytes.len());
            out.push_str(&text[start..i]);
            continue;
        }
        if c <= b' ' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(char::from(c));
        }
        i += 1;
    }
    out.trim().to_owned()
}

/// Whether `text`, a normalised line, is one the runner keeps to itself,
/// with `macros` the names of the macros defined.
fn kept(text: &str, macros: &[String]) -> bool {
    let mut words = text.split([' ', ':']).filter(|word| !word.is_empty());
    let Some(first) = words.next() else {
        return false;
    };
    let is_kept = |word: &str| {
        let word = word.strip_prefix('.').unwrap_or(word).to_ascii_lowercase();
        KEPT.contains(&word.as_str()) || macros.iter().any(|name| name.eq_ignore_ascii_case(&word))
    };
    // A label in column 0 comes first; the listing has lost the column, so
    // either of the first two words may be the directive.
    is_kept(first) || words.next().is_some_and(is_kept)
}

/// The names of the macros the listing defines.
fn macro_names(lines: &[Listed]) -> Vec<String> {
    let mut names = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.text.split(' ').collect();
        let is_macro = |word: &str| {
            word.strip_prefix('.')
                .unwrap_or(word)
                .eq_ignore_ascii_case("macro")
        };
        match words.as_slice() {
            [macro_, name, ..] if is_macro(macro_) => {
                names.push((*name).to_owned());
            }
            [name, macro_, ..] if is_macro(macro_) => {
                names.push(name.trim_end_matches(':').to_owned());
            }
            _ => {}
        }
    }
    names
}

/// The final value of each symbol, from a `--sym` file.
fn symbols(text: &str) -> HashMap<String, i64> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(": EQU 0x")?;
            let value = u32::from_str_radix(value.trim(), 16).ok()?;
            Some((name.to_owned(), i64::from(value.cast_signed())))
        })
        .collect()
}

/// The labels whose value changed in the final pass, with the value they had
/// before it, from the listing's messages. In its final pass SjASMPlus uses
/// a label's earlier value until the line that defines it.
fn earlier(listing: &str) -> HashMap<String, i64> {
    const CHANGED: &str = "): warning: Label has different value in pass 3: previous value ";
    let mut lines: HashMap<u32, i64> = HashMap::new();
    for row in listing.lines() {
        let Some((head, rest)) = row.split_once(CHANGED) else {
            continue;
        };
        let line = head.rsplit_once('(').and_then(|(_, n)| n.parse().ok());
        let value = rest.split(' ').next().and_then(|v| v.parse().ok());
        if let (Some(line), Some(value)) = (line, value) {
            lines.insert(line, value);
        }
    }
    listed(listing)
        .into_iter()
        .filter_map(|listed| {
            let value = lines.get(&listed.line)?;
            let label = listed.text.split([' ', ':']).next()?;
            Some((label.to_owned(), *value))
        })
        .collect()
}

/// Evaluates conditions and counts from the symbol table, and records what
/// it cannot.
struct Listing {
    values: HashMap<String, i64>,
    /// Labels' values before the final pass, used until they are defined.
    earlier: HashMap<String, i64>,
    failures: Vec<String>,
}

impl Listing {
    fn value(&mut self, expr: &Expr) -> Result<i64, String> {
        let lookup = |name: &str| {
            self.earlier
                .get(name)
                .or_else(|| self.values.get(name))
                .copied()
        };
        let result = eval(expr, &lookup);
        if let Err(message) = &result {
            self.failures.push(message.clone());
        }
        result
    }
}

impl Host for Listing {
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String> {
        self.value(expr)
    }

    fn is_used(&mut self, name: Option<&str>) -> bool {
        self.failures
            .push(format!("IFUSED {name:?} needs what SjASMPlus used"));
        false
    }

    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.value(expr).map(|value| Evaluated::new(value, false))
    }

    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String> {
        self.values.insert(name.to_owned(), value);
        Ok(())
    }
}

/// Evaluates `expr` as SjASMPlus does, in 32 bits, for the operators the
/// recorded conditions and counts use. Anything else is an error.
fn eval(expr: &Expr, values: &dyn Fn(&str) -> Option<i64>) -> Result<i64, String> {
    let text = || expr.syntax().text().trim().to_owned();
    let truth = |b: bool| if b { -1 } else { 0 };
    let value = match expr {
        Expr::Literal(literal) => {
            let token = literal.token().ok_or_else(text)?;
            number(token.text()).ok_or_else(|| format!("no value for `{}`", text()))?
        }
        Expr::Name(name) => {
            let token = name.token().ok_or_else(text)?;
            values(token.text()).ok_or_else(|| format!("no symbol `{}`", token.text()))?
        }
        Expr::Paren(paren) => eval(&paren.expr().ok_or_else(text)?, values)?,
        Expr::Unary(unary) => {
            let op = unary.op().ok_or_else(text)?.text().to_ascii_lowercase();
            let v = eval(&unary.operand().ok_or_else(text)?, values)?;
            match op.as_str() {
                "-" => -v,
                "+" => v,
                "!" => truth(v == 0),
                "~" => !v,
                "high" => (v >> 8) & 0xFF,
                "low" => v & 0xFF,
                _ => return Err(format!("no operator `{op}` in `{}`", text())),
            }
        }
        Expr::Binary(binary) => {
            let op = binary.op().ok_or_else(text)?.text().to_ascii_lowercase();
            let a = eval(&binary.lhs().ok_or_else(text)?, values)?;
            let b = eval(&binary.rhs().ok_or_else(text)?, values)?;
            let shift = u32::try_from(b & 31).unwrap_or(0);
            match op.as_str() {
                "+" => a.wrapping_add(b),
                "-" => a.wrapping_sub(b),
                "*" => a.wrapping_mul(b),
                "/" if b != 0 => a / b,
                "%" if b != 0 => a % b,
                "&" => a & b,
                "|" => a | b,
                "^" => a ^ b,
                "<<" => a << shift,
                ">>" => a >> shift,
                ">>>" => i64::from(word(a) >> shift),
                "==" | "=" => truth(a == b),
                "!=" | "<>" => truth(a != b),
                "<" => truth(a < b),
                ">" => truth(a > b),
                "<=" => truth(a <= b),
                ">=" => truth(a >= b),
                "&&" => truth(a != 0 && b != 0),
                "||" => truth(a != 0 || b != 0),
                _ => return Err(format!("no operator `{op}` in `{}`", text())),
            }
        }
        Expr::Conditional(cond) => {
            let c = eval(&cond.condition().ok_or_else(text)?, values)?;
            let branch = if c == 0 {
                cond.else_expr()
            } else {
                cond.then_expr()
            };
            eval(&branch.ok_or_else(text)?, values)?
        }
        _ => return Err(format!("cannot evaluate `{}`", text())),
    };
    Ok(i64::from(word(value).cast_signed()))
}

/// The low 32 bits of `value`.
fn word(value: i64) -> u32 {
    u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0)
}

/// Reads a number written as the recorded sources write them.
fn number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(|&c| c != '_' && c != '\'').collect();
    let lower = digits.to_ascii_lowercase();
    let (body, radix) = if let Some(rest) = lower.strip_prefix("0x") {
        (rest, 16)
    } else if let Some(rest) = lower.strip_prefix('$').or(lower.strip_prefix('#')) {
        (rest, 16)
    } else if let Some(rest) = lower.strip_prefix('%') {
        (rest, 2)
    } else if let Some(rest) = lower.strip_suffix('h') {
        (rest, 16)
    } else if let Some(rest) = lower
        .strip_suffix('b')
        .filter(|r| r.bytes().all(|b| b == b'0' || b == b'1'))
    {
        (rest, 2)
    } else {
        (lower.as_str(), 10)
    };
    i64::from_str_radix(body, radix).ok()
}

/// A line the runner handed over.
struct Handed {
    /// The line its start was written on in the file, unless substitution
    /// made it.
    line: Option<u32>,
    text: String,
}

/// Runs `source`, written as `name`, and returns the lines it hands over,
/// and its diagnostics and host failures.
fn run(
    name: &str,
    source: &str,
    profile: Profile,
    values: HashMap<String, i64>,
    earlier: HashMap<String, i64>,
) -> (Vec<Handed>, Vec<String>) {
    let mut runner = Runner::new(
        name,
        source,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::predefined(3, 0, 0),
    )
    .expect("a SjASMPlus profile");
    let mut host = Listing {
        values,
        earlier,
        failures: Vec::new(),
    };
    let mut lines = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        let text = normalise(line.line().syntax().text());
        if text.is_empty() {
            continue;
        }
        if let Some(label) = line.line().label().and_then(|label| label.name()) {
            host.earlier.remove(label.text());
        }
        lines.push(Handed {
            line: written_on(&line.span(), runner.provenance(), source),
            text,
        });
    }
    let mut problems: Vec<String> = runner
        .diagnostics()
        .iter()
        .map(|(_, d)| format!("{:?}: {}", d.kind(), d.message()))
        .collect();
    problems.extend(host.failures);
    (lines, problems)
}

/// The line of `source` that `span`'s first character copied straight from
/// it is on, if one is: a character a define or argument gave comes from
/// elsewhere, and a line a macro or repeat brought in has none.
fn written_on(span: &Span, provenance: &Provenance, source: &str) -> Option<u32> {
    let start = span.range().start().to_usize();
    let end = span.range().end().to_usize();
    (start..end).find_map(|at| {
        let at = TextSize::try_from(at).ok()?;
        let one = Span::new(span.text(), TextRange::at(at, TextSize::new(1))?);
        if !provenance.sites(one).is_empty() {
            return None;
        }
        match provenance.trace(one)?.text() {
            TextId::File(_) => Some(line_of(source, provenance.trace(one)?.range().start())),
            TextId::Expansion(_) => None,
        }
    })
}

/// The line `offset` is on in `text`, counting from 1, with SjASMPlus's
/// line endings.
fn line_of(text: &str, offset: TextSize) -> u32 {
    let end = offset.to_usize().min(text.len());
    let bytes = &text.as_bytes()[..end];
    let mut line = 1;
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1)) {
            (b'\r', Some(b'\n')) | (b'\n', Some(b'\r')) => {
                line += 1;
                i += 2;
            }
            (b'\r' | b'\n', _) => {
                line += 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    line
}

/// Compares the runner's lines with the listing's, and returns the first
/// difference.
fn compare(handed: &[Handed], listed: &[Listed]) -> Result<(), String> {
    let macros = macro_names(listed);
    let mut at = 0;
    for (n, line) in handed.iter().enumerate() {
        let next = loop {
            let Some(next) = listed.get(at) else {
                return Err(format!(
                    "line {n} handed over, `{}`, is not in the listing",
                    line.text
                ));
            };
            if next.text == line.text {
                break next;
            }
            // A structure instance whose braces span lines is one line to
            // the runner, and one for each line in the listing.
            if let Some(last) = joined(&listed[at..], &line.text) {
                at += last;
                break next;
            }
            if !kept(&next.text, &macros) {
                return Err(format!(
                    "the listing ran `{}` (line {}), where the runner handed over `{}`",
                    next.text, next.line, line.text
                ));
            }
            at += 1;
        };
        // A line a macro, repeat or dot repeater brought in is listed on
        // its call's line or its own, so only the others are compared.
        if let Some(number) = line.line
            && !next.brought
            && number != next.line
        {
            return Err(format!(
                "`{}` is on line {} in the listing, {number} in the runner",
                line.text, next.line
            ));
        }
        at += 1;
    }
    if let Some(next) = listed[at..].iter().find(|next| !kept(&next.text, &macros)) {
        return Err(format!(
            "the listing ran `{}` (line {}) after the runner finished",
            next.text, next.line
        ));
    }
    Ok(())
}

/// How many lines after the first of `listed` join with it to make `text`,
/// if they do.
fn joined(listed: &[Listed], text: &str) -> Option<usize> {
    let mut so_far = listed.first()?.text.clone();
    for (n, next) in listed.iter().enumerate().skip(1) {
        if !text.starts_with(&so_far) || so_far.len() >= text.len() {
            return None;
        }
        so_far.push(' ');
        so_far.push_str(&next.text);
        if so_far == text {
            return Some(n);
        }
    }
    None
}

/// Compares one case, returning what went wrong.
fn check(case: &Case) -> Result<(), String> {
    let stem = data().join(case.file.trim_end_matches(".asm"));
    let read = |ext: &str| {
        let bytes = std::fs::read(stem.with_extension(ext)).expect("a recorded file");
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let profile = if case.cpu == "Z80N" {
        Profile::SJASMPLUS_1_24_0.with_zxnext()
    } else {
        Profile::SJASMPLUS_1_24_0
    };
    let name = Path::new(&case.file)
        .file_name()
        .and_then(|name| name.to_str())
        .expect("a file name");
    let listing = read("lst");
    let (handed, problems) = run(
        name,
        &read("asm"),
        profile,
        symbols(&read("sym")),
        earlier(&listing),
    );
    // A feature the runner reports as not supported yet is no difference in
    // the lines it ran, which are still compared.
    if let Some(problem) = problems
        .iter()
        .find(|problem| !problem.starts_with("Unsupported:"))
    {
        return Err(format!("the runner reported {problem}"));
    }
    compare(&handed, &listed(&listing))
}

#[test]
fn every_suite_keeps_its_count() {
    let mut counts = BTreeMap::new();
    for case in cases() {
        *counts
            .entry(format!("{}/{}", case.suite, case.outcome))
            .or_insert(0) += 1;
    }
    let expected: BTreeMap<String, usize> = COUNTS
        .iter()
        .map(|(key, count)| ((*key).to_owned(), *count))
        .collect();
    assert_eq!(counts, expected);
    let manifest = std::fs::read_to_string(data().join("manifest.json")).expect("manifest");
    for (key, count) in COUNTS {
        assert!(
            manifest.contains(&format!("\"{key}\": {count}")),
            "the manifest does not count {count} for {key}"
        );
    }
}

#[test]
fn the_runner_hands_over_the_lines_sjasmplus_ran() {
    let mut failures = String::new();
    let mut failed = 0;
    let cases = cases();
    for case in &cases {
        if let Err(message) = check(case) {
            failed += 1;
            if failed <= 20 {
                let _ = writeln!(failures, "{}: {message}", case.file);
            }
        }
    }
    assert!(
        failed == 0,
        "{failed} of {} cases differ:\n{failures}",
        cases.len()
    );
}

#[test]
fn the_comparison_can_fail() {
    let listing = "# file opened: t.asm\n 1    0000               IF 1\n 2    0000 00            nop\n 3    0001               ELSE\n 4    0001 ~             halt\n 5    0001               ENDIF\n";
    let source = " IF 1\n nop\n ELSE\n halt\n ENDIF\n";
    let profile = Profile::SJASMPLUS_1_24_0;
    let (handed, problems) = run("t.asm", source, profile, HashMap::new(), HashMap::new());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(compare(&handed, &listed(listing)), Ok(()));
    // The other branch, as if the runner had inverted the condition.
    let inverted = listing
        .replace("0000 00            nop", "0000 ~             nop")
        .replace("0001 ~             halt", "0001 76            halt");
    assert!(compare(&handed, &listed(&inverted)).is_err());
    // A line the runner dropped.
    let (fewer, _) = run(
        "t.asm",
        " IF 1\n ELSE\n halt\n ENDIF\n",
        profile,
        HashMap::new(),
        HashMap::new(),
    );
    assert!(compare(&fewer, &listed(listing)).is_err());
    // A line on another line number.
    let (moved, _) = run(
        "t.asm",
        "\n IF 1\n nop\n ELSE\n halt\n ENDIF\n",
        profile,
        HashMap::new(),
        HashMap::new(),
    );
    assert!(compare(&moved, &listed(listing)).is_err());
}
