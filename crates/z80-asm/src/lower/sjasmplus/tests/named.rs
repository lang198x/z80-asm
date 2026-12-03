//! Warnings about names: a label named as an operator word, and a `\` in
//! a file name, against what SjASMPlus 1.24.0 printed for each.

use asm198x_ir::NexCommand;

use super::*;

/// Every warning lowering gives for `program`, and the file names its
/// operations write or read, or every refusal.
fn run(program: &str) -> Result<(Vec<String>, Vec<String>), String> {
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
    let (mut warnings, mut names) = (Vec::new(), Vec::new());
    while let Some(active) = runner.next_line(&mut Plain) {
        let mut binaries = |name: &str| (name == "sub/x.bin").then(|| b"ab".to_vec());
        let lowered = line(&active, &profile, Cpu::Z80, &Nothing, &mut binaries)
            .map_err(|diagnostic| diagnostic.message().to_owned())?;
        warnings.extend(lowered.warnings());
        for op in lowered.items.into_iter().filter_map(|item| item.op) {
            match op {
                Operation::SaveRaw { name, .. }
                | Operation::SaveCpr { name, .. }
                | Operation::SymbolMap { name, .. }
                | Operation::SaveNex(NexCommand::Open { name, .. }) => names.push(name),
                Operation::SaveTape { file, .. } => names.push(file),
                _ => {}
            }
        }
    }
    if let Some((_, diagnostic)) = runner.diagnostics().first() {
        return Err(diagnostic.message().to_owned());
    }
    Ok((warnings, names))
}

fn warnings(program: &str) -> Vec<String> {
    run(program)
        .unwrap_or_else(|problem| panic!("{program}: {problem}"))
        .0
}

fn collides(name: &str) -> String {
    format!(
        "Label collides with one of the operator keywords, try capitalizing it or other name: \
         {name}"
    )
}

#[test]
fn a_label_named_as_an_operator_word_is_warned_of() {
    for (program, name) in [
        ("low: nop\n", "low"),
        ("LOW: nop\n", "LOW"),
        ("sizeof: nop\n", "sizeof"),
        ("low equ 5\n", "low"),
        ("low = 5\n", "low"),
        ("low defl 5\n", "low"),
        ("low\n", "low"),
        ("xor equ 5 : nop\n", "xor"),
        (" struct low\na byte\n ends\n", "low"),
    ] {
        assert_eq!(warnings(program), [collides(name)], "{program}");
    }
    // Mixed case, a module's name before it, or a local label's, makes a
    // different name; `-ok` silences it.
    for program in [
        "Low: nop\n",
        " module m\nlow: nop\n endmodule\n",
        "x:\n.low: nop\n",
        "low: nop ; opkeyword-ok\n",
        " macro low\n endm\n",
    ] {
        assert_eq!(warnings(program), Vec::<String>::new(), "{program}");
    }
}

#[test]
fn a_backslash_in_a_file_name_becomes_a_slash() {
    let program = " device zxspectrum48\n org $8000\n incbin \"sub\\x.bin\"\n \
                   savebin \"sub\\o.bin\",$8000,2\n labelslist \"sub\\l.lbl\"\n \
                   cspectmap \"sub\\m.map\"\n savebin \"p.bin\",$8000,2\n";
    let (warned, names) = run(program).expect("it lowers");
    let contains = |name: &str| {
        format!(
            "File name contains \\, use / instead (\\ fails on most of the supported \
             platforms): {name}"
        )
    };
    // `LABELSLIST` reads its name in the first pass, where SjASMPlus shows
    // no warning.
    assert_eq!(
        warned,
        [
            contains("sub\\x.bin"),
            contains("sub\\o.bin"),
            contains("sub\\m.map")
        ]
    );
    assert_eq!(names, ["sub/o.bin", "sub/l.lbl", "sub/m.map", "p.bin"]);
    let next = " device zxspectrumnext\n savenex open \"sub\\n.nex\",$8000\n";
    assert_eq!(
        run(next).expect("it lowers"),
        (vec![contains("sub\\n.nex")], vec!["sub/n.nex".to_owned()])
    );
}
