//! Forms Asm198x's own SjASMPlus layer read before this one took its place,
//! against what SjASMPlus 1.24.0 did with each measured program.

use asm198x_ir::Operation;

use super::opt::{hex, refuses, run};
use super::*;
use crate::lower::{Lowered, Place, Warning};

/// What `source`, one line, lowers to, an item each, and its warnings.
fn lowered(source: &str) -> (Vec<String>, Vec<String>) {
    lowered_on(source, "")
}

/// As [`lowered`], after the line `before`, if there is one.
fn lowered_on(source: &str, before: &str) -> (Vec<String>, Vec<String>) {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        &format!("{before}{source}"),
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("source small enough to read");
    if !before.is_empty() {
        runner.next_line(&mut Plain).expect("the line before");
    }
    let active = runner.next_line(&mut Plain).expect("a line");
    let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
        .unwrap_or_else(|problem| panic!("{source}: {}", problem.message()));
    let items = lowered.items.iter().map(|item| {
        let op = match &item.op {
            None => String::new(),
            Some(Operation::Entry(_)) => "entry".to_owned(),
            Some(Operation::Org(at)) => format!("org {:?}", eval(at)),
            Some(Operation::SymbolMap { name, .. }) => format!("map {name:?}"),
            Some(_) => "bytes".to_owned(),
        };
        format!("{}|{op}", item.label.as_deref().unwrap_or(""))
    });
    (items.collect(), lowered.warnings().collect())
}

#[test]
fn end_takes_an_entry_with_or_without_its_dot() {
    for source in ["x: end 5\n", "x: .end 5\n"] {
        let (items, _) = lowered(source);
        assert_eq!(items, ["x|entry"], "{source}");
    }
    let (items, _) = lowered("x: .end\n");
    assert_eq!(items, ["x|"]);
    refuses(" end 1,2\n", "Unexpected: ,2");
}

#[test]
fn a_negative_block_moves_the_address_back() {
    let back = "Negative BLOCK moves PC backwards";
    // The address is 0 here, and wraps to 16 bits.
    let (items, warnings) = lowered("x: ds -1\n");
    assert_eq!(items, ["x|", "|org Ok(65535)"]);
    assert_eq!(warnings, [back]);
    let (_, warnings) = lowered(" ds -2,7,8,9\n");
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.contains(&back.to_owned()), "{warnings:?}");
}

/// The statements `source`, one line, says the address wraps after.
fn wraps(source: &str) -> Vec<usize> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        source,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("source small enough to read");
    let active = runner.next_line(&mut Plain).expect("a line");
    line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None)
        .expect("it lowers")
        .wraps
}

#[test]
fn a_block_with_nothing_left_to_fill_wraps_the_address() {
    // Measured from $FFFF: `assert $==0` holds after each of the first, and
    // `assert $==$10000` after `ds 1`.
    for source in ["ds 0", "block 0,1", "ds 1,5", "ds 2,1,2", "ds 2,1,2,3"] {
        assert_eq!(wraps(&format!(" {source}\n")), [0], "{source}");
    }
    for source in ["ds 1", "ds 2,5", "ds -1", "db 1", "align 2"] {
        assert_eq!(wraps(&format!(" {source}\n")), [0; 0], "{source}");
    }
}

#[test]
fn an_at_sign_keeps_equ_and_defl_from_being_read() {
    for (source, rest) in [
        ("x @equ 5", "equ 5"),
        ("x: @EQU  5", "EQU  5"),
        ("x @defl 5", "defl 5"),
        ("x @.equ 5", ".equ 5"),
    ] {
        refuses(
            &format!("{source}\n"),
            &format!("Unrecognized instruction: {rest}"),
        );
    }
}

#[test]
fn opt_turns_the_next_on_and_off() {
    assert_eq!(hex(" opt --zxnext\n nextreg 7,2\n"), "ed910702");
    assert_eq!(
        hex(" opt --zxnext\n mul de\n mul d,e\n mul\n"),
        "ed30ed30ed30"
    );
    assert_eq!(hex(" opt --zxnext=cspect\n break\n exit\n"), "fd00dd00");
    for off in [
        " opt --zxnext=cspect --zxnext\n break\n",
        " opt push\n opt --zxnext\n opt pop\n mul d,e\n",
        " opt --zxnext\n opt reset\n nextreg 7,2\n",
        " opt --zxnext\n mul e,d\n",
    ] {
        assert!(run(off).is_err(), "{off}");
    }
}

#[test]
fn exa_exd_and_inf_are_short_for_instructions() {
    assert_eq!(hex(" exa\n exd\n inf\n"), "08ebed70");
    refuses(" exa 1\n", "Unexpected: 1");
    assert!(run(" .inf\n").is_err());
}

#[test]
fn an_unnamed_cspectmap_leaves_the_name_to_the_host() {
    let (items, _) = lowered_on(" cspectmap\n", " device zxspectrum48\n");
    assert_eq!(items, ["|map \"\""]);
}

#[test]
fn every_byte_directive_reads_a_long_string_without_a_warning() {
    for keyword in ["db", "defb", "dm", "defm", "byte", "dc", "dz", ".dc"] {
        let (_, warnings) = lowered(&format!(" {keyword} 'ABCDE'\n"));
        assert!(warnings.is_empty(), "{keyword}: {warnings:?}");
    }
}

#[test]
fn a_number_label_is_an_address_only() {
    for keyword in ["=", "defl", "equ"] {
        refuses(
            &format!("1 {keyword} 5\n"),
            "Number labels are allowed as address labels only, not for DEFL/=/EQU: 1",
        );
    }
}

#[test]
fn sldopt_comment_needs_its_words() {
    assert_eq!(hex(" SLDOPT COMMENT wpmem, logpoint\n"), "");
    refuses(" SLDOPT COMMENT\n", "[SLDOPT COMMENT] invalid keyword: ");
    refuses(" SLDOPT COMMENT a,\n", "[SLDOPT COMMENT] invalid keyword: ");
    refuses(" SLDOPT COMMENT a b\n", "Unexpected: b");
}

/// In a `DISP $4000,6` block whose bytes go to `$8000` in page 3, with
/// `known` defined there and nothing else.
struct Displaced;

impl Known for Displaced {
    fn defined(&self, name: &str) -> bool {
        name == "known"
    }

    fn value(&self, name: &str) -> Option<i64> {
        (name == "known").then_some(0x4000)
    }

    fn pc(&self) -> Option<i64> {
        Some(0x4000)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        match place {
            Place::Address | Place::LabelAddress("known") => Some(0x8000),
            Place::Page | Place::LabelPage("known") => Some(6),
            Place::PhysicalPage | Place::LabelPhysicalPage("known") => Some(3),
            _ => None,
        }
    }
}

/// `program`'s one line, lowered with what `known` says.
fn one_line(program: &str, known: &dyn Known) -> Result<Lowered, String> {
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
    let active = runner.next_line(&mut Numbers).expect("a line");
    line(&active, &profile, Cpu::Z80, known, &mut |_| None)
        .map_err(|diagnostic| diagnostic.message().to_owned())
}

#[test]
fn the_dollar_forms_ask_the_host_for_an_address_or_page() {
    for (form, value) in [
        ("$$", 6),
        ("$$$", 0x8000),
        ("$$$$", 3),
        ("$$known", 6),
        ("$$$known", 0x8000),
        ("$$$$known+1", 4),
    ] {
        let lowered = one_line(&format!(" dw {form}\n"), &Displaced).expect(form);
        let Some(Operation::Words(values)) = &lowered.items[0].op else {
            panic!("{form} makes no word");
        };
        let given = values[0].eval_with(&|_| None, None, 0).expect(form);
        assert_eq!(given & 0xFFFF, value, "{form}");
    }
    let refusal = |line: &str| one_line(line, &Displaced).err().expect(line);
    assert_eq!(refusal(" dw $$other\n"), "Label not found: other");
}

#[test]
fn disp_opens_a_block_and_ent_closes_it() {
    refuses(" ent\n", "ENT should be after DISP");
    refuses(" disp\n", "[DISP] Syntax error in <address>:");
    refuses(
        " disp 1,2\n",
        "[DISP] <page number> is accepted only in device mode",
    );
    let again = one_line(" phase 5\n", &Displaced).expect("ignored");
    assert!(again.items.is_empty());
    assert_eq!(again.warned, [Warning::DisplacedTwice]);
    for word in ["ent", "dephase", "unphase", "endt"] {
        let closed = one_line(&format!(" {word}\n"), &Displaced).expect(word);
        assert!(matches!(
            closed.items[0].op,
            Some(Operation::PseudoPc(None))
        ));
    }
}

#[test]
fn ns_and_s_are_conditions_for_all_but_jr() {
    assert_eq!(
        hex(" ret ns\n ret s\n jp ns,1\n JP S,1\n call ns,1\n call s,1\n"),
        "f0f8f20100fa0100f40100fc0100"
    );
    assert!(run(" jr s,$\n").is_err());
}

/// `Hl` is a label, as SjASMPlus reads a register only in one case.
#[test]
fn a_register_in_mixed_case_is_a_label() {
    for line in ["ld Hl,1", "push Af", "inc Bc", "ret Nz", "ex Af,af'"] {
        let source = format!(" {line}\n");
        assert!(run(&source).is_err(), "{line}");
    }
    assert_eq!(hex(" LD HL,1\n ld hl,1\n"), "210100210100");
}

#[test]
fn cspects_watched_ranges_need_its_option() {
    assert_eq!(
        hex(" opt --zxnext=cspect\n setbrk $11,$4567,$ABCD\n clrbrk $22,$5678,$BCDE\n"),
        "ed01116745cdabed02227856debc"
    );
    refuses(
        " opt --zxnext\n setbrk 1,2,3\n",
        "[SETBRK] fake instruction \"setbrk\" must be specifically enabled by --zxnext=cspect option",
    );
    refuses(
        " opt --zxnext=cspect\n clrbrk 1,2\n",
        "[CLRBRK] syntax: CLRBRK <type>, <start_address>, <end_address>",
    );
}
