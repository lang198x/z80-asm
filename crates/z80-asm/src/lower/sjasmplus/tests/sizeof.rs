//! `SIZEOF` and what it counts by, against SjASMPlus 1.24.0. The counting
//! is Asm198x's to do.

use super::*;
use crate::expand::sjasmplus::SizeMark;
use crate::lower::{LabelSize, Place, Size, label_size};

/// Says every label has 7 bytes, but for `nope`.
struct Sizes;

impl Known for Sizes {
    fn defined(&self, name: &str) -> bool {
        name != "nope"
    }

    fn value(&self, _: &str) -> Option<i64> {
        Some(0)
    }

    fn pc(&self) -> Option<i64> {
        Some(0)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        matches!(place, Place::LabelSize(name) if name != "nope").then_some(7)
    }
}

/// The marks before each line of `program` and what its label counts as.
type Counted = (Vec<Vec<SizeMark>>, Vec<LabelSize>);

fn counted(program: &str) -> Result<Counted, String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("a program");
    let (mut marks, mut sized) = (Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Numbers) {
        marks.push(runner.take_size_marks(false));
        line(&active, &profile, Cpu::Z80, &Sizes, &mut |_| None)
            .map_err(|problem| problem.message().to_owned())?;
        sized.extend(label_size(&active));
    }
    marks.push(runner.take_size_marks(true));
    if let Some((_, problem)) = runner.diagnostics().first() {
        return Err(problem.message().to_owned());
    }
    Ok((marks, sized))
}

#[test]
fn sizeof_takes_a_name_with_or_without_parentheses() {
    for size in [
        "sizeof(a)",
        "SIZEOF(a)",
        "sizeof a",
        "sizeof (a)",
        "sizeof( a )",
    ] {
        assert!(counted(&format!(" dw {size}\n")).is_ok(), "{size}");
    }
    for size in ["SizeOf(a)", "sizeof(a", "sizeof(1)"] {
        assert!(counted(&format!(" dw {size}\n")).is_err(), "{size}");
    }
    assert_eq!(
        counted(" dw sizeof(nope)\n").err().as_deref(),
        Some("Label not found: nope")
    );
    // Alone it is a label's name.
    assert!(counted("sizeof equ 5\n dw sizeof+1\n").is_ok());
}

#[test]
fn each_label_says_how_it_counts() {
    let program = "a: nop\n.l: nop\nb equ 5\nc = 5\n1: nop\n nop\n\
                   \x20struct s\nx word\n ends\nq s\n";
    let (_, sized) = counted(program).expect("a program");
    let expected = [
        ("a", false, Size::Counted),
        ("a.l", true, Size::Counted),
        ("b", false, Size::None),
        ("c", false, Size::None),
        ("s", false, Size::Fixed(2)),
        ("q", false, Size::Fixed(2)),
    ];
    let given: Vec<_> = sized
        .iter()
        .map(|label| (label.name.as_str(), label.local, label.size))
        .collect();
    assert_eq!(given, expected);
}

#[test]
fn marks_come_before_the_line_after_them() {
    use SizeMark::{Close, Local, Main, Module, Open};
    let marks = |program: &str| counted(program).expect("a program").0;
    assert_eq!(
        marks(" db 1 :.: db 2 :: db 3\n"),
        [vec![], vec![Local], vec![Main], vec![Close]]
    );
    // The label on a call is outside the macro, and each call is apart.
    assert_eq!(
        marks(" macro m\n nop\n endm\na: m\n m\n"),
        [vec![], vec![Open], vec![Close, Open], vec![Close, Close]]
    );
    // So is one on a `MODULE` line.
    assert_eq!(
        marks("a: module m\n nop\n endmodule\n nop\n"),
        [vec![], vec![Module], vec![], vec![Close], vec![Close]]
    );
}

#[test]
fn a_label_after_a_bang_takes_no_local_names() {
    for (program, names) in [
        ("a:\n!b:\n.l:\n", &["a", "b", "a.l"][..]),
        ("a:\n!.b:\n.l:\n", &["a", "a.b", "a.l"]),
        ("a:\n!@b:\n.l:\n", &["a", "b", "a.l"]),
        ("a:\n!b = 5\n.l:\n", &["a", "b", "a.l"]),
        (
            " struct s\nx byte\n ends\na:\n!i s\n.l:\n",
            &["s", "a", "i", "a.l"],
        ),
    ] {
        let (_, sized) = counted(program).expect("a program");
        let given: Vec<_> = sized.iter().map(|label| label.name.as_str()).collect();
        assert_eq!(given, names, "{program}");
    }
    let refused = counted("!m macro\n nop\n endm\n").expect_err("a refusal");
    assert_eq!(refused, "[MACRO] Illegal macroname: !m");
}
