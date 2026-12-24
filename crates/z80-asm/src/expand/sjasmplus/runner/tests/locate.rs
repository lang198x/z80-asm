//! Where the runner's lines came from: `locate`, `calls` and `path`.

use super::*;

/// A call running a line: its name, the line it is on, and the line its
/// `MACRO` is on.
type Called = (String, u32, Option<u32>);

/// Each line handed over, with where it starts and the calls running it:
/// `(file: text, line, column, calls)`.
fn placed(files: &[(&str, &str)]) -> Vec<(String, u32, u32, Vec<Called>)> {
    let files: HashMap<&str, &str> = files.iter().copied().collect();
    let mut runner = Runner::new(
        "main.asm",
        files["main.asm"],
        Vec::new(),
        |path: &str| files.get(path).map(|text| (*text).to_owned()),
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let mut host = TestHost::default();
    let mut lines = Vec::new();
    while let Some(line) = runner.next_line(&mut host) {
        let at = runner.locate(line.span()).expect("a place");
        let calls = runner
            .calls(&line)
            .into_iter()
            .map(|call| (call.name, call.at.line, call.defined.map(|d| d.line)))
            .collect();
        let text = line.line().syntax().text().trim().to_owned();
        let file = runner.path(at.file).expect("a file").to_owned();
        lines.push((format!("{file}: {text}"), at.line, at.column, calls));
    }
    lines
}

#[test]
fn a_line_is_placed_where_it_was_written() {
    assert_eq!(
        placed(&[("main.asm", " nop\r\n\tdb 1 : halt\n")]),
        [
            ("main.asm: nop".to_owned(), 1, 1, vec![]),
            ("main.asm: db 1".to_owned(), 2, 1, vec![]),
            // The segment after the colon starts at the blank after it.
            ("main.asm: halt".to_owned(), 2, 8, vec![]),
        ]
    );
}

#[test]
fn a_body_line_is_placed_in_the_body_with_the_calls_that_ran_it() {
    let text = "m MACRO\n DUP 2\n db 1\n EDUP\n ENDM\n nop\n m\n";
    let call = ("m".to_owned(), 7, Some(1));
    let repeat = ("DUP".to_owned(), 2, None);
    assert_eq!(
        placed(&[("main.asm", text)]),
        [
            ("main.asm: nop".to_owned(), 6, 1, vec![]),
            (
                "main.asm: db 1".to_owned(),
                3,
                1,
                vec![repeat.clone(), call.clone()]
            ),
            ("main.asm: db 1".to_owned(), 3, 1, vec![repeat, call]),
        ]
    );
}

#[test]
fn an_included_line_is_placed_in_its_file() {
    let main = "m MACRO\n INCLUDE \"inc.asm\"\n ENDM\n m\n";
    assert_eq!(
        placed(&[("main.asm", main), ("inc.asm", "\n db 9\n")]),
        [(
            "inc.asm: db 9".to_owned(),
            2,
            1,
            vec![("m".to_owned(), 4, Some(1))]
        )]
    );
}

#[test]
fn a_line_that_starts_with_a_define_is_placed_where_the_define_was_written() {
    // The start of `mylab: nop` is the define's text, on line 1.
    assert_eq!(
        placed(&[("main.asm", " DEFINE L mylab\nL: nop\n")]),
        [("main.asm: mylab: nop".to_owned(), 1, 11, vec![])]
    );
}

#[test]
fn a_span_the_runner_did_not_make_has_no_place() {
    let runner = Runner::new(
        "main.asm",
        " nop\n",
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let elsewhere = Span::new(
        TextId::File(lang198x_syntax::FileId::new(9)),
        lang198x_syntax::TextRange::empty(TextSize::ZERO),
    );
    assert_eq!(runner.locate(elsewhere), None);
    assert_eq!(runner.path(lang198x_syntax::FileId::new(9)), None);
}

#[test]
fn a_problem_at_the_end_of_a_line_is_placed_just_after_it() {
    // `ld a,` wants a value after the comma, where the line has ended.
    let files: HashMap<&str, &str> = [
        ("main.asm", " nop\n ld a,\n include \"x.inc\"\n"),
        ("x.inc", " nop\n\n  ld b,\n"),
    ]
    .into_iter()
    .collect();
    let mut runner = Runner::new(
        "main.asm",
        files["main.asm"],
        Vec::new(),
        |path: &str| files.get(path).map(|text| (*text).to_owned()),
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a SjASMPlus profile");
    let mut host = TestHost::default();
    while runner.next_line(&mut host).is_some() {}
    let placed: Vec<(String, u32, u32)> = runner
        .diagnostics()
        .into_iter()
        .filter(|(_, diagnostic)| diagnostic.range().is_empty())
        .map(|(text, diagnostic)| {
            let at = runner
                .locate(Span::new(text, diagnostic.range()))
                .expect("a place");
            let file = runner.path(at.file).expect("a file").to_owned();
            (file, at.line, at.column)
        })
        .collect();
    assert_eq!(
        placed,
        [("main.asm".to_owned(), 2, 7), ("x.inc".to_owned(), 3, 8)]
    );
}

#[test]
fn a_line_changed_to_dos_is_whole_and_keeps_its_place() {
    let source = b" define q \"\xC0\"\n encoding \"dos\"\n db q,\"\xE9\"\n define r \"\xC0\xBF\"\n db r\n db '\xC3\xA9'\n";
    let source = crate::source_bytes::from_bytes(source).expect("text");
    let expected = [
        (&b"db \"\x80\",\"\xA9\""[..], 3),
        // Changed as it was defined, then again here.
        (b"db \"\xB0 \"", 5),
        (b"db '\x83\xD8'", 6),
    ];
    let expected = expected.map(|(bytes, line)| {
        let text = crate::source_bytes::text(bytes);
        (crate::source_bytes::to_bytes(&text).into_owned(), line)
    });
    let given: Vec<_> = placed(&[("main.asm", &source)])
        .into_iter()
        .map(|(text, line, _, _)| {
            let text = text.trim_start_matches("main.asm: ");
            (crate::source_bytes::to_bytes(text).into_owned(), line)
        })
        .collect();
    assert_eq!(given, expected);
}
