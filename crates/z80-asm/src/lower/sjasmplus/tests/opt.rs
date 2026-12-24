//! `OPT`, read by the runner and lowered, against what SjASMPlus 1.24.0
//! did with each measured program.

use super::*;
use crate::expand::WarningSwitches;

/// The bytes `program` writes from address 0 and the warnings lowering
/// gave, or every refusal, the runner's then lowering's, a line each.
pub(super) fn run(program: &str) -> Result<(String, Vec<String>), String> {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let mut bytes = Vec::new();
    let mut warnings = Vec::new();
    let mut refused = Vec::new();
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = match line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None) {
            Ok(lowered) => lowered,
            Err(diagnostic) => {
                refused.push(diagnostic.message().to_owned());
                continue;
            }
        };
        warnings.extend(lowered.warnings());
        for op in lowered.items.iter().filter_map(|item| item.op.as_ref()) {
            let pc = i64::try_from(bytes.len()).unwrap_or(0);
            bytes.extend(
                crate::lower::encode::encode_at(op, &|_| None, pc)
                    .ok_or("an operation that does not encode")?,
            );
        }
    }
    let mut problems: Vec<String> = runner
        .diagnostics()
        .iter()
        .map(|(_, diagnostic)| diagnostic.message().to_owned())
        .collect();
    problems.extend(refused);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    Ok((bytes.iter().map(|b| format!("{b:02x}")).collect(), warnings))
}

pub(super) fn hex(program: &str) -> String {
    run(program)
        .unwrap_or_else(|problems| panic!("{program}: {problems}"))
        .0
}

pub(super) fn refuses(program: &str, message: &str) {
    let found = run(program).expect_err(program);
    assert!(
        found.lines().any(|line| line == message),
        "{program}: {found}"
    );
}

#[test]
fn double_commas_separate_instructions_under_a() {
    // Measured: `and a,b` and `sub a,b` repeat by default, and are one
    // instruction each under `a`, where `,,` repeats.
    assert_eq!(hex(" and a,b\n sub a,b\n"), "a7a09790");
    assert_eq!(
        hex(" opt --syntax=a\n and a,b\n sub a,b\n and b,,c\n ld a,b,,c,d\n"),
        "a090a0a1784a"
    );
    // The gate's `ADD ADC SBC lone operand under abfw`, without the `w`
    // this path does not take yet.
    assert_eq!(
        hex(" opt --syntax=abf\n add (hl)\n adc c\n sbc (ix+1)\n"),
        "8689dd9e01"
    );
}

#[test]
fn fakes_warn_or_are_refused() {
    let (bytes, warnings) = run(" opt --syntax=f\n ld bc,de\n").expect("assembles");
    assert_eq!(bytes, "424b");
    assert_eq!(warnings, ["Fake instruction: ld bc,de"]);
    assert_eq!(
        run(" ld bc,de\n").expect("assembles").1,
        Vec::<String>::new()
    );
    let refused = "Fake instructions are not enabled: ld bc,de";
    refuses(" opt --syntax=F\n ld bc,de\n", refused);
    refuses(" opt --nofakes\n ld bc,de\n", refused);
    // Options add up: a later `OPT` keeps the fakes off.
    refuses(" opt --syntax=F\n opt --syntax=a\n ld bc,de\n", refused);
    // Not fakes: a lone operand to `add`, and `ex af`.
    assert_eq!(hex(" opt --syntax=F\n add b\n ex af\n"), "8008");
}

#[test]
fn m_and_the_brackets_change_what_memory_is() {
    assert_eq!(hex(" opt --syntax=M\n add a,m\n ld m,b\n"), "8670");
    // `B`: parentheses only group; `(c)` stays the port.
    assert_eq!(
        hex(" opt --syntax=B\n ld a,(1)\n ld a,[1]\n out (c),a\n"),
        "3e013a0100ed79"
    );
    refuses(" opt --syntax=B\n ld a,(hl)\n", "Label not found: hl");
    refuses(" opt --syntax=B\n ld a,(ix+1)\n", "Label not found: ix");
    // `b`: parentheses only for memory, so a value in them is refused.
    assert_eq!(
        hex(" opt --syntax=b\n ld a,(hl)\n ld hl,(5)\n ld a,(ix+1)\n"),
        "7e2a0500dd7e01"
    );
    refuses(
        " opt --syntax=b\n ld b,(5)\n",
        "Illegal instruction (can't access memory)",
    );
    refuses(
        " opt --syntax=b\n add a,(5)\n",
        "Illegal instruction (can't access memory)",
    );
    assert_eq!(hex(" ld b,(5)\n add a,(5)\n"), "0605c605");
}

#[test]
fn push_pop_and_reset_keep_and_restore_the_options() {
    assert_eq!(hex(" opt push --syntax=F\n opt pop\n ld bc,de\n"), "424b");
    assert_eq!(
        hex(" opt reset push --syntax=F\n opt pop\n ld bc,de\n"),
        "424b"
    );
    assert_eq!(hex(" opt --syntax=F\n opt reset\n ld bc,de\n"), "424b");
    // "[OPT] no previous syntax found" is only a warning.
    assert_eq!(hex(" opt pop\n nop\n"), "00");
    assert_eq!(hex(" opt listoff liston --cleanonerror\n nop\n"), "00");
    assert_eq!(hex(" opt --reversepop\n pop af,bc\n"), "c1f1");
}

#[test]
fn what_opt_cannot_read_is_refused() {
    refuses(
        " opt bogus\n",
        "[OPT] invalid command (valid commands: push, pop, reset, liston, listoff, listall, \
         listact, listmc): bogus",
    );
    refuses(" opt --raw=x\n", "[OPT] invalid/failed option: --raw=x");
    refuses(" opt --syntax=q\n", "Unrecognized syntax option: q");
    refuses(" opt --syntax=l\n", "Syntax option not implemented yet: l");
    refuses(" opt -W\n", "no argument after -W: opt -W");
}

#[test]
fn b_reads_only_a_whole_operand_in_parentheses_as_memory() {
    // `ParseExpressionMemAccess`: parentheses that close before the end of
    // the operand only group.
    for (line, bytes) in [
        ("ld b,(5)+1", "0606"),
        ("ld b,(5)*2", "060a"),
        ("ld b,(1)+(2)", "0603"),
        ("ld bc,(5)+1", "010600"),
        ("add a,(5)+1", "c606"),
        ("ld hl,(5)+1", "210600"),
        ("ld (hl),(5)+1", "3606"),
        ("ld (ix+1),(5)+1", "dd360106"),
        ("cp (5)+1", "fe06"),
        ("jp (5)", "c30500"),
        ("call (5)", "cd0500"),
        ("jr (0)", "18fe"),
    ] {
        assert_eq!(hex(&format!(" opt --syntax=b\n {line}\n")), bytes, "{line}");
    }
    for line in [
        "ld b,((5)+1)",
        "ld (hl),(5)",
        "ld (ix+1),(5)",
        "rst (8)",
        "im (1)",
        "bit (1),a",
        "set (1),(ix+1),b",
        "cp (5)",
        "ld b,(5)-1,c,(6)",
    ] {
        refuses(
            &format!(" opt --syntax=b\n {line}\n"),
            "Illegal instruction (can't access memory)",
        );
    }
}

#[test]
fn a_value_may_start_with_a_group_in_every_instruction() {
    for (line, bytes) in [
        ("jp (5)+1", "c30600"),
        ("jp (5)+(6)", "c30b00"),
        ("jp nz,(5)+1", "c20600"),
        ("add a,((5))", "c605"),
        ("in a,(5)+1", "db06"),
        ("in a,5,a,6", "db05db06"),
        ("in f,(c)", "ed70"),
        ("in (c)", "ed70"),
        ("in b,(c)", "ed40"),
        ("out (c),0", "ed71"),
        ("out 5,a", "d305"),
        ("out (5)*2,a", "d30a"),
    ] {
        assert_eq!(hex(&format!(" {line}\n")), bytes, "{line}");
    }
    assert!(run(" jp (hl)+1\n").is_err());
}

#[test]
fn next_instructions_take_a_value_in_parentheses() {
    let next = |line: &str| hex(&format!(" opt --zxnext\n {line}\n"));
    assert_eq!(next("add hl,(5)"), "ed340500");
    assert_eq!(next("add hl,(5)+1"), "ed340600");
    assert_eq!(next("add de,(5)"), "ed350500");
    assert_eq!(next("nextreg (5),a"), "ed9205");
}

#[test]
fn pairs_of_operands_are_an_instruction_each() {
    for (line, bytes) in [
        ("ld b,4,c,6", "06040e06"),
        ("ld a,(hl),b,(hl)", "7e46"),
        ("ld hl,5,de,6", "210500110600"),
        ("ld bc,de,hl,bc", "424b6069"),
        ("in b,(c),c,(c)", "ed40ed48"),
        ("out (5),a,(6),a", "d305d306"),
        ("nextreg 5,6,7,8", "ed910506ed910708"),
        ("jp nz,1,z,2", "c20100ca0200"),
        ("call nz,1,z,2", "c40100cc0200"),
        ("jr nz,0,z,0", "20fe28fc"),
        ("jp nz,1,2", "c20100c30200"),
    ] {
        assert_eq!(hex(&format!(" opt --zxnext\n {line}\n")), bytes, "{line}");
    }
    assert!(run(" ld a,b,c\n").is_err());
}

#[test]
fn a_local_label_does_not_start_with_a_digit() {
    refuses(".2 nop\n", "Invalid character at start of labelname: 2");
    refuses(".2\n", "Invalid character at start of labelname: 2");
    assert_eq!(hex(" .2 nop\n.x2 nop\n"), "000000");
}

/// The warnings `program` gets, from lowering and then the runner, in a pass
/// that starts with `switches`; and the switches it leaves.
fn switched(program: &str, switches: WarningSwitches) -> (Vec<String>, WarningSwitches) {
    let profile = Profile::SJASMPLUS_1_24_0;
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        profile,
        Defines::default(),
    )
    .expect("starts");
    runner.set_warning_switches(switches);
    let mut warnings = Vec::new();
    while let Some(active) = runner.next_line(&mut Numbers) {
        let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut |_| None).expect(program);
        warnings.extend(lowered.warnings());
    }
    let runs = runner.take_warnings();
    warnings.extend(runs.iter().map(|(_, warning)| warning.message()));
    assert!(runner.diagnostics().is_empty(), "{program}");
    (warnings, runner.warning_switches())
}

/// The start of each warning `program` gets.
fn warned(program: &str) -> Vec<String> {
    let (warnings, _) = switched(program, WarningSwitches::default());
    warnings
        .iter()
        .map(|w| w.split([':', ' ']).next().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn w_turns_named_warnings_off_and_on() {
    assert_eq!(warned(" opt -Wno-out0\n out (c),0\n"), [""; 0]);
    assert_eq!(warned(" opt -Wno-all\n out (c),0\n db 1.5,\"\"\n"), [""; 0]);
    assert_eq!(
        warned(" opt -Wno-out0 -Wall\n out (c),0\n"),
        ["'out"],
        "the last one holds"
    );
    // `push`, `pop` and `reset` leave them alone.
    assert_eq!(
        warned(" opt push -Wno-out0\n opt pop\n opt reset\n out (c),0\n"),
        [""; 0]
    );
}

#[test]
fn w_fake_is_a_syntax_option() {
    assert_eq!(warned(" opt -Wfake\n ld bc,de\n"), ["Fake"]);
    assert_eq!(warned(" opt -Wall\n ld bc,de\n"), ["Fake"]);
    assert_eq!(warned(" opt -Wfake\n opt reset\n ld bc,de\n"), [""; 0]);
    assert_eq!(
        warned(" opt push -Wfake\n ld bc,de\n opt pop\n ld bc,de\n"),
        ["Fake"]
    );
    assert_eq!(
        warned(" opt -Wno-all\n opt --syntax=f\n ld bc,de\n"),
        ["Fake"]
    );
}

#[test]
fn warnings_off_at_first_can_be_turned_on() {
    let reads = " ld a,(5)\n db 1.0\n";
    assert_eq!(warned(reads), [""; 0]);
    assert_eq!(
        switched(&format!(" opt -Wall\n{reads}"), WarningSwitches::default()).0,
        [
            "Reading memory at low address: 5",
            "decimal part is ignored: 1.0"
        ]
    );
    for (line, warns) in [
        ("ld a,(255)", true),
        ("ld a,(256)", false),
        ("ld hl,(5)", true),
        ("ld bc,(5)", true),
        ("ld sp,(5)", true),
        ("ld ix,(5)", true),
        ("ld (5),a", false),
        ("ld (5),hl", false),
        ("ld a,(-5)", false),
        ("ld a,(ix+5)", false),
        ("ld a,(5) ; rdlow-ok", false),
        ("ld a,[5]", false),
        ("in a,(5)", false),
    ] {
        let program = format!(" opt -Wrdlow\n {line}\n");
        assert_eq!(!warned(&program).is_empty(), warns, "{line}");
    }
}

#[test]
fn a_w_name_that_is_no_warning_is_warned_of() {
    let one = |program| switched(program, WarningSwitches::default()).0;
    assert_eq!(
        one(" opt -Wbogus\n"),
        ["unknown warning id in -W option: bogus"]
    );
    assert_eq!(
        one(" opt -Wno-Fake\n"),
        ["unknown warning id in -W option: Fake"]
    );
    assert_eq!(one(" opt -Wno-\n"), ["unknown warning id in -W option:"]);
    assert_eq!(one(" opt -Wno-dispmempage -Wno-behost\n"), [""; 0]);
}

#[test]
fn a_pass_starts_with_the_switches_the_last_one_left() {
    let program = " out (c),0\n opt -Wno-out0\n";
    let (first, left) = switched(program, WarningSwitches::default());
    assert_eq!(first.len(), 1);
    assert_eq!(switched(program, left).0, [""; 0]);
}

#[test]
fn i_reads_instructions_directives_and_registers_in_any_case() {
    for (program, bytes) in [
        ("lD a,(iX+1),B,c", "dd7e0141"),
        ("ld Hl,(5)\n ld a,IxH\n ld iYh,b", "2a0500dd7cfd60"),
        ("ex aF,Af'\n ex De,Hl\n ex (Sp),hL", "08ebe3"),
        ("Push aF,De,Ix\n jp (iX)", "f5d5dde5dde9"),
        ("Dup 2\n inc b\n eDup\n nop", "040400"),
        ("rept 2\n Rept 2\n inc b\n Endr\n endr", "04040404"),
        ("Macro mm\n inc b\n endm\n mm", "04"),
        (".3 Inc a", "3c3c3c"),
        // The block words that skipping looks for keep one case.
        ("if 0\n Else\n inc b\n endif\n nop", "00"),
    ] {
        assert_eq!(
            hex(&format!(" opt --syntax=i\n {program}\n")),
            bytes,
            "{program}"
        );
    }
}

#[test]
fn i_leaves_conditions_operators_and_names_as_they_were() {
    for program in [
        "jr Nz,$",
        "jp Pe,$",
        "ret Nc",
        "ld a,Low 5",
        "macro mm\n inc b\n endm\n Mm",
        "macro mm\n inc b\n Endm\n mm",
        "if 1\n inc b\n EndIf",
        "opt reset\n Ld a,1",
    ] {
        let program = format!(" opt --syntax=i\n {program}\n");
        assert!(run(&program).is_err(), "{program}");
    }
}

#[test]
fn the_r800s_multiplies() {
    assert_eq!(
        hex(" mulub a,b\n mulub a,c\n mulub a,d\n mulub e\n MULUB A,B\n"),
        "edc1edc9edd1edd9edc1"
    );
    assert_eq!(
        hex(" muluw hl,bc\n muluw hl,sp\n muluw bc\n"),
        "edc3edf3edc3"
    );
    refuses(" mulub a,h\n", "Illegal instruction: mulub a,h");
    refuses(" mulub a\n", "Illegal instruction: mulub a");
    refuses(" muluw hl,de\n", "Illegal instruction: muluw hl,de");
    refuses(" mulub a,b,a,c\n", "Unexpected: ,a,c");
}
