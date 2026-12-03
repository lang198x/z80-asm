//! `OPT`, read by the runner and lowered, against what SjASMPlus 1.24.0
//! did with each measured program.

use super::*;

/// The bytes `program` writes from address 0 and the warnings lowering
/// gave, or every refusal, the runner's then lowering's, a line each.
fn run(program: &str) -> Result<(String, Vec<String>), String> {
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

fn hex(program: &str) -> String {
    run(program)
        .unwrap_or_else(|problems| panic!("{program}: {problems}"))
        .0
}

fn refuses(program: &str, message: &str) {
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
    // Not supported yet, rather than read wrongly.
    for program in [
        " opt --syntax=abfw\n",
        " opt --syntax=i\n",
        " opt --syntax=s\n",
        " opt --dirbol\n",
        " opt --zxnext\n",
        " opt -Wno-fake\n",
    ] {
        assert!(run(program).is_err(), "{program}");
    }
}
