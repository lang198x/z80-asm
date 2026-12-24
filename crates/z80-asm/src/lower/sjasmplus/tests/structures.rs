//! Structures, read by the runner and lowered, against the bytes and
//! labels SjASMPlus 1.24.0 gave each measured probe.

use std::cell::RefCell;

use super::*;

/// The labels defined so far, and the address.
#[derive(Default)]
struct Labels {
    values: RefCell<BTreeMap<String, i64>>,
    pc: RefCell<i64>,
}

impl Known for Labels {
    fn defined(&self, name: &str) -> bool {
        self.values.borrow().contains_key(name)
    }

    fn value(&self, name: &str) -> Option<i64> {
        self.values.borrow().get(name).copied()
    }

    fn pc(&self) -> Option<i64> {
        Some(*self.pc.borrow())
    }
}

/// The bytes `program` writes, from address 0, and the labels it defines,
/// in one pass: a name must be defined above where it is used. Or every
/// refusal, the runner's then lowering's, a line each.
fn built(program: &str) -> Result<(String, BTreeMap<String, i64>), String> {
    built_warned(program).map(|(hex, labels, _)| (hex, labels))
}

/// What a program built: its bytes, its labels and the warnings lowering
/// gave.
type Built = (String, BTreeMap<String, i64>, Vec<String>);

/// As [`built`], with the warnings lowering gave.
fn built_warned(program: &str) -> Result<Built, String> {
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
    let labels = Labels::default();
    let mut bytes: Vec<u8> = Vec::new();
    let mut refusals = Vec::new();
    let mut warned = Vec::new();
    while let Some(active) = runner.next_line(&mut Numbers) {
        *labels.pc.borrow_mut() = i64::try_from(bytes.len()).unwrap_or(0);
        let lowered = match line(&active, &profile, Cpu::Z80, &labels, &mut |_| None) {
            Ok(lowered) => lowered,
            Err(diagnostic) => {
                refusals.push(diagnostic.message().to_owned());
                continue;
            }
        };
        warned.extend(lowered.warnings());
        // Where a label is placed, between a `PseudoPc` and the next.
        let mut placed = None;
        for item in lowered.items {
            let pc = placed.unwrap_or(i64::try_from(bytes.len()).unwrap_or(0));
            *labels.pc.borrow_mut() = pc;
            let value = |expr: &Ir| {
                expr.eval(&labels.values.borrow(), pc, 0)
                    .map_err(|error| error.to_string())
            };
            if let Some(label) = &item.label {
                let at = match &item.op {
                    Some(Operation::Equ(expr)) => value(expr)?,
                    _ => pc,
                };
                labels.values.borrow_mut().insert(label.clone(), at);
            }
            match &item.op {
                Some(Operation::Bytes(values)) => {
                    for v in values {
                        bytes.push((value(v)? & 0xFF) as u8);
                    }
                }
                Some(Operation::Words(values)) => {
                    for v in values {
                        bytes.extend(((value(v)? & 0xFFFF) as u16).to_le_bytes());
                    }
                }
                Some(Operation::Sized { width, values, .. }) => {
                    for v in values {
                        bytes.extend(&value(v)?.to_le_bytes()[..usize::from(*width)]);
                    }
                }
                // Raw output holds zeros for reserved space.
                Some(Operation::Reserve(count)) => bytes.resize(bytes.len() + count, 0),
                Some(Operation::PseudoPc(at)) => placed = at.as_ref().map(value).transpose()?,
                Some(Operation::Equ(_) | Operation::StructSymbol(_) | Operation::Assert { .. })
                | None => {}
                Some(_) => return Err("an operation not built here".to_owned()),
            }
        }
    }
    let mut refused: Vec<String> = runner
        .diagnostics()
        .iter()
        .map(|(_, diagnostic)| diagnostic.message().to_owned())
        .collect();
    refused.extend(refusals);
    if !refused.is_empty() {
        return Err(refused.join("\n"));
    }
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok((hex, labels.values.into_inner(), warned))
}

/// The bytes `program` writes.
fn hex(program: &str) -> String {
    match built(program) {
        Ok((hex, _)) => hex,
        Err(message) => panic!("{program}: {message}"),
    }
}

/// The value of each of `names` once `program` has run.
fn values_of(program: &str, names: &[&str]) -> Vec<i64> {
    let (_, labels) = built(program).unwrap_or_else(|message| panic!("{message}"));
    names
        .iter()
        .map(|name| *labels.get(*name).unwrap_or_else(|| panic!("no {name}")))
        .collect()
}

#[test]
fn ends_defines_the_size_and_member_offsets() {
    // `STRUCT binds size and member offsets`.
    let program = " STRUCT Pt\nx BYTE 0\ny BYTE 0\nw WORD 0\n ENDS\n db Pt, Pt.x, Pt.y, Pt.w\n";
    assert_eq!(hex(program), "04000102");
    // `STRUCT embeds a structure and flattens its paths`.
    let program = " STRUCT H\nx0 BYTE 0\ny0 BYTE 0\n ENDS\n STRUCT B\nn BYTE 0\nhb H\n ENDS\n \
                   db B, B.n, B.hb, B.hb.x0, B.hb.y0\n";
    assert_eq!(hex(program), "0300010102");
    // `STRUCT member spellings DB DW DS and no-init`.
    let program = " STRUCT B\nactive BYTE\npAddr WORD\npSeq DW $0000\nloop DB $00\npad DS 2\n \
                   ENDS\n db B, B.active, B.pAddr, B.pSeq, B.loop, B.pad\n";
    assert_eq!(hex(program), "080001030506");
    // `STRUCT unlabeled member reserves without a name`.
    assert_eq!(
        hex(" STRUCT R\n BYTE 9\nf BYTE 0\n ENDS\n db R, R.f\n"),
        "0201"
    );
    // `STRUCT wide member types D24 and DWORD`.
    assert_eq!(
        hex(" STRUCT U\nf D24 0\ng DWORD 0\n ENDS\n db U, U.f, U.g\n"),
        "070003"
    );
    // `STRUCT with an initial offset`.
    assert_eq!(hex(" STRUCT P, 4\nf BYTE 0\n ENDS\n db P, P.f\n"), "0504");
    // `STRUCT under a module takes its prefix`.
    let program = " MODULE m\n STRUCT S\nf BYTE 0\ng WORD 0\n ENDS\n db S, S.g\n ENDMODULE\n \
                   db m.S, m.S.g\n";
    assert_eq!(hex(program), "03010301");
}

#[test]
fn blocks_and_alignment_take_the_bytes_sjasmplus_gives() {
    // Measured: 00 00 00 00 aa aa aa aa, then 08 02 04, with a warning that
    // the instance is misaligned.
    let program = " STRUCT S\nf # 2\ng ## 4\nh ALIGN 8,$aa\n ENDS\nx S\n db S,S.g,S.h\n";
    assert_eq!(hex(program), "00000000aaaaaaaa080204");
    // `ds` with a fill keeps its low byte; `STRUCT reserves via DS times
    // count`.
    assert_eq!(hex(" STRUCT S\ng DS 2,$1ff\n ENDS\nx S\n db S\n"), "ffff02");
    assert_eq!(
        hex(" STRUCT S\na BYTE 0\nb BYTE 0\n ENDS\nbuf ds S * 3\n db 9\n"),
        "00000000000009"
    );
}

#[test]
fn an_instance_writes_defaults_or_its_initialiser_and_labels_its_members() {
    let hitbox = " STRUCT Hitbox\nx0 BYTE 0\nx1 BYTE 0\ny0 BYTE 1\ny1 BYTE 0\n ENDS\n";
    // `STRUCT instance initialiser list`, without its last line.
    let program = format!(
        "{hitbox}a Hitbox {{ $02, $0e, $00, $07 }}\nb Hitbox\nc Hitbox {{ $11, $22 }}\n\
         d Hitbox {{ , $33 }}\ne Hitbox {{ }}\nf Hitbox {{ $11, }}\n Hitbox {{ $00, $02, $00, $06 }}\n"
    );
    assert_eq!(
        hex(&program),
        "020e00070000010011220100003301000000010011000100000200 06".replace(' ', "")
    );
    assert_eq!(values_of(&program, &["c", "c.x1", "c.y1"]), [8, 9, 11]);
    // `STRUCT instance initialiser list without braces`.
    let program = format!(
        "{hitbox}a Hitbox $2, $d, $0, $7\n Hitbox $3, $d, $0, $7\n\
                           b Hitbox $11, $22\nc Hitbox , $33\n"
    );
    assert_eq!(hex(&program), "020d0007030d00071122010000330100");
    // `STRUCT initialiser list across lines`.
    let program = format!(
        "{hitbox}a Hitbox {{ $11, $22, ; x0, x1\n $33, $44 }} ; y0, y1\n Hitbox {{\n $55, ; one\n\n \
         ; comment\n $66,\n $77\n}}\nb Hitbox {{ $11\n $22 $33,\n $44 }}\nc Hitbox {{ $11\n , $22 }}\n\
         d Hitbox {{ $11,\n$22, $33, $44 }}\n"
    );
    assert_eq!(hex(&program), "1122334455667700112233441100220011223344");
}

#[test]
fn an_embedded_structure_takes_a_group_and_its_labels_nest() {
    // `STRUCT initialiser nested group for an embedded member`, without
    // its two `ld` lines, which load 1 and 2.
    let program = " STRUCT In\np BYTE 5\nq BYTE 6\n ENDS\n STRUCT Out\nh BYTE 1\ni In\nt BYTE 9\n \
                   ENDS\na Out { $11, {$22, $33}, $44 }\nb Out { $11, $22, $33, $44 }\n\
                   c Out { $11, {$22}, $44 }\nd Out { $11, {}, $44 }\ne Out { $11, {,$33}, $44 }\n\
                   f Out { {$22}, $44 }\ng Out $11, {$22, $33}, $44\nh Out {\n $11,\n {$22,\n $33}\n}\n";
    assert_eq!(
        hex(program),
        "1122334411223344112206441105064411053344012206441122334411223309"
    );
    assert_eq!(values_of(program, &["a.i", "a.i.q"]), [1, 2]);
    // `STRUCT instantiation emits defaults and binds addresses`.
    let program = " STRUCT Pt\nx BYTE 5\nw WORD $1234\n ENDS\n STRUCT Box\ntl Pt\nn BYTE 9\n ENDS\n\
                   p1 Pt\nb1 Box\n dw p1, p1.x, p1.w, b1.tl.w, b1.n\n";
    assert_eq!(hex(program), "0534120534120900000000010004000600");
    // An embedded structure's defaults may be given where it is embedded.
    let program = " STRUCT In\np BYTE 5\nq BYTE 6\n ENDS\n STRUCT Out\ni In { 7 }\nt BYTE 9\n \
                   ENDS\nx Out\n";
    assert_eq!(hex(program), "070609");
}

#[test]
fn values_take_the_member_width() {
    // `STRUCT initialiser values take the member width`.
    let program = " STRUCT P\nw WORD 0\nb BYTE 0\nt D24 0\nq DWORD 0\n ENDS\n\
                   i P { $1234, $56, $123456, $12345678 }\nj P { $1234 }\n";
    assert_eq!(hex(program), "3412565634127856341234120000000000000000");
    // A default is cut to its width. SjASMPlus also warns of the cut, at
    // the member and at each instance; those warnings are not given yet.
    let program = " STRUCT D\nb BYTE $1FF\nw WORD -1\nt D24 $1234567\nq DWORD -1\n ENDS\nx D\n";
    assert_eq!(hex(program), "ffffff674523ffffffff");
}

#[test]
fn a_designed_address_labels_without_writing() {
    // Measured: 34 12 34 12 00 00.
    let program = " STRUCT S\nf BYTE 1\n ENDS\nx S = $1234\n dw x, x.f, $\n";
    assert_eq!(hex(program), "341234120000");
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    // An instance above its structure is an unknown instruction, in every
    // pass, as each pass starts with no structures.
    assert!(built("a S\n STRUCT S\nx BYTE 7\n ENDS\n").is_err());
    let refused = |program: &str| built(program).expect_err(program);
    let refuses = |program: &str, message: &str| {
        let found = refused(program);
        assert!(
            found.lines().any(|line| line == message),
            "{program}: {found}"
        );
    };
    refuses(
        " STRUCT S\nf BYTE 1\n IF 0\ng BYTE 2\n ENDIF\n ENDS\n db S\n",
        "[STRUCT] Unexpected: IF 0",
    );
    refuses(" STRUCT S\nf BYTE 1\n ENDS junk\n", "Unexpected: junk");
    refuses(" STRUCT S\nf BYTE 1,2\n ENDS\n", "[STRUCT] Unexpected: ,2");
    refuses(
        " STRUCT S\nf BLOCK\n ENDS\n",
        "[STRUCT] Expression expected",
    );
    refuses(
        " STRUCT S\n1 BYTE 1\n ENDS\n",
        "[STRUCT] Number labels not allowed within structs",
    );
    refuses(
        " STRUCT S\nf BYTE 1\n ENDS\n STRUCT S\ng BYTE 1\n ENDS\n",
        "[STRUCT] Structure already exist: S",
    );
    refuses(
        " STRUCT S\nf BYTE 1\n",
        "[STRUCT] Unexpected end of structure",
    );
    refuses(
        " STRUCT S\nf BYTE 1\n ENDS\nx S { 1, 2 }\n",
        "closing } missing",
    );
    refuses(" STRUCT S\nf ALIGN 3\n ENDS\n", "[ALIGN] Illegal align");
    refuses(
        " STRUCT S\nf TEXT 0\n ENDS\n",
        "[STRUCT] Expression for length of text expected (1..8192)",
    );
    // A `STRUCT` refused before its body leaves the body to run, so its
    // `ENDS` has no structure.
    refuses(" STRUCT 1S\nf BYTE 1\n ENDS\n", "Invalid labelname: 1S");
    refuses(
        " STRUCT S,\nf BYTE 1\n ENDS\n",
        "[STRUCT] Offset syntax error",
    );
    refuses(
        " STRUCT S 2\nf BYTE 1\n ENDS\n",
        "[STRUCT] syntax error, unexpected",
    );
    refuses(" db 1\n ENDS\n", "[ENDS] End structure without structure");
    refuses(
        " STRUCT S\nf ALIGN 4,300\n ENDS\n",
        "[ALIGN] Illegal align fill-byte",
    );
    refuses(
        " STRUCT S\nf DS 2,\n ENDS\n",
        "[STRUCT] Expression expected",
    );
    refuses(
        " STRUCT S, later\nf BYTE 1\n ENDS\n",
        "[STRUCT] Forward reference",
    );
    // A name with no value is refused where it is read: at the member, in
    // an embedded structure's initialiser, and in an instance's.
    for program in [
        " STRUCT S\nf BYTE nope\n ENDS\n",
        " STRUCT A\na BYTE 1\n ENDS\n STRUCT B\nb A {nope}\n ENDS\n",
        " STRUCT S\nf BYTE 1\n ENDS\nx S {nope}\n",
    ] {
        assert!(built(program).is_err(), "{program}");
    }
    // Too many bytes for a `TEXT`, or no braces around them.
    for program in [
        " STRUCT S\nf TEXT 2,{1,2,3}\n ENDS\n",
        " STRUCT S\nf TEXT 2,\"ab\"\n ENDS\n",
        " STRUCT S\nf TEXT 2\n ENDS\nx S {{\"abc\"}}\n",
    ] {
        assert!(built(program).is_err(), "{program}");
    }
}

#[test]
fn structures_are_found_as_sjasmplus_finds_them() {
    // Measured: 01 01 01 00, from inside the module, with `@`, and from
    // outside with the module's name.
    let program = " MODULE m\n STRUCT S\nf BYTE 1\n ENDS\nx S\ny @m.S\n ENDMODULE\nz m.S\n \
                   db m.x.f\n";
    assert_eq!(hex(program), "01010100");
    // Measured: 03 01, a structure named under the last label.
    assert_eq!(
        hex("lab:\n STRUCT .S\nf BYTE 3\n ENDS\nx .S\n db lab.S\n"),
        "0301"
    );
    // Measured: three zeros of `TEXT`, then 04; comments are no members.
    assert_eq!(
        hex(" STRUCT S\nf TEXT 3\ng BYTE 4 ; four\n// c\n ENDS ; end\nx S\n db S\n"),
        "0000000404"
    );
}

#[test]
fn nested_structures_copy_their_groups() {
    // Measured: 05 00 06 for `x`; `y`'s braces leave `c` its default, 06,
    // and SjASMPlus refuses the line, which writes 07 00 06 first.
    let program = " STRUCT A\na BYTE 1\n ENDS\n STRUCT B\nb A\n DS 1\nc BYTE 2\n ENDS\n \
                   STRUCT C\nc B {{5},6}\n ENDS\nx C\n db C, C.c.b.a\n";
    assert_eq!(hex(program), "0500060300");
    let program = format!(
        "{}y C {{{{{{7}}}},8}}\n",
        program.trim_end_matches(" db C, C.c.b.a\n")
    );
    assert_eq!(built(&program).expect_err("refused"), "closing } missing");
}

/// The bytes `program` writes and the warnings lowering gave.
fn warned_by(program: &str) -> (String, Vec<String>) {
    match built_warned(program) {
        Ok((hex, _, warned)) => (hex, warned),
        Err(message) => panic!("{program}: {message}"),
    }
}

#[test]
fn a_default_too_wide_is_warned_of_at_each_instance_that_takes_it() {
    // Measured: SjASMPlus warns at the definition, which its runner reads,
    // and again at each instance that falls back to the default. An
    // initialiser's value is the assembler's to warn of.
    let wide = " struct s\na byte 300\nb word 70000\nc d24 $1000000\nd dword -1\n ends\n";
    let each = [
        "value 0x12C is truncated to 8bit value: 0x2C",
        "value 0x11170 is truncated to 16bit value: 0x1170",
        "value 0x1000000 is truncated to 24bit value: 0x000000",
    ];
    let (bytes, warned) = warned_by(&format!("{wide}x s\n s\n"));
    assert_eq!(bytes, "2c7011000000ffffffff".repeat(2));
    assert_eq!(warned, [each, each].concat());
    let (_, warned) = warned_by(&format!("{wide}x s {{1, 2, 3, 4}}\n"));
    assert_eq!(warned, Vec::<String>::new());
}

#[test]
fn a_labelled_instance_its_align_does_not_divide_is_warned_of() {
    let s = " struct s\na byte 1\n align 4\nb byte 2\n ends\n";
    let misaligned = |by: i64| {
        format!("Struct s did use ALIGN 4 in definition, but here it is misaligned by {by} bytes")
    };
    // At 1, 3 bytes short; unlabelled, no warning; at a designed 6, 2 short
    // and at 8, none.
    let (bytes, warned) = warned_by(&format!("{s} db 0\nx s\n s\ny s = 6\nz s = 8\n"));
    assert_eq!(bytes, "0001000000020100000002");
    assert_eq!(warned, [misaligned(3), misaligned(2)]);
    let (_, warned) =
        warned_by(" module m\n struct s\na byte 1\n align 2\n ends\n endmodule\n db 0\nx m.s\n");
    assert_eq!(
        warned,
        ["Struct m.s did use ALIGN 2 in definition, but here it is misaligned by 1 bytes"]
    );
}

#[test]
fn a_designed_address_without_a_label_makes_nothing_and_is_warned_of() {
    let (bytes, warned) = warned_by(" struct s\na byte 1\n ends\n s = $8000\n");
    assert_eq!(bytes, "");
    assert_eq!(
        warned,
        ["[STRUCT] designed address without label = no effect"]
    );
}

#[test]
fn a_structure_is_marked_and_its_instances_are_labels() {
    let program = " struct S\nf byte\n ends\ns S\nv S = $4000\n";
    let mut runner = Runner::new(
        "main.asm",
        program,
        Vec::new(),
        |_: &str| None,
        Profile::SJASMPLUS_1_24_0,
        Defines::default(),
    )
    .expect("a program");
    let mut marked = Vec::new();
    let mut labels = Vec::new();
    while let Some(active) = runner.next_line(&mut Numbers) {
        let profile = Profile::SJASMPLUS_1_24_0;
        let lowered = line(&active, &profile, Cpu::Z80, &Labels::default(), &mut |_| {
            None
        })
        .expect("it lowers");
        for item in lowered.items {
            match (item.label, item.op) {
                (None, Some(Operation::StructSymbol(name))) => marked.push(name),
                (Some(name), None) => labels.push(name),
                _ => {}
            }
        }
    }
    assert_eq!(marked, ["S", "S.f"]);
    assert_eq!(labels, ["s", "s.f", "v", "v.f"]);
}

#[test]
fn text_members_take_strings_and_values_in_braces() {
    // Measured. The last default fills the rest, and an instance's bytes
    // leave the defaults after them.
    for (default, initialiser, bytes) in [
        ("5", "", "0000000000"),
        ("5,{\"ab\"}", "", "6162626262"),
        ("5,{\"ab\",0}", "", "6162000000"),
        ("5,{}", "", "0000000000"),
        ("5,{$41,\"b\"+1}", "", "4163636363"),
        ("5,{\"ab\",\n \"c\"}", "", "6162636363"),
        ("5,{\"wxyz\",46}", "{ {\"ab\"} }", "6162797a2e"),
        ("5,{\"wxyz\",46}", "{ {'a'|128,\n 'b'} }", "e162797a2e"),
        ("5,{\"wxyz\",46}", "{ , }", "7778797a2e"),
    ] {
        let program = format!(" STRUCT S\nf TEXT {default}\ng BYTE 9\n ENDS\n S {initialiser}\n");
        let (hex, _) = built(&program).unwrap_or_else(|why| panic!("{program}: {why}"));
        assert_eq!(hex.replace(' ', ""), format!("{bytes}09"), "{program}");
    }
}

#[test]
fn an_at_sign_keeps_a_macro_from_being_used() {
    // Measured: `@` before the word, with or without blanks between.
    let program = "db MACRO x\n @dw x\n ENDM\n db 1\n @db 2\nx @ db 3\n";
    let (hex, labels) = built(program).expect("builds");
    assert_eq!(hex.replace(' ', ""), "01000203");
    assert_eq!(labels["x"], 3);
}

#[test]
fn dirbol_reads_directives_in_column_0() {
    for (program, bytes) in [
        (
            "if 1\ndb 1\nendif\nif 0\nlab else\ndb 2\nelse\ndb 3\nendif\n",
            "0103",
        ),
        ("dup 2\ndb 1\nedup\n", "0101"),
        ("m macro\ndb 1\nendm\n m\nm\n", "01"),
        ("db 1\ndb: db 2\n db db\n", "010201"),
        // `END` is always a label there.
        ("end\n.end\n db 4\n", "04"),
        (".2 db 1\n.(1+1) db 2\n.db 3\n", "0101020203"),
        ("struct S\na byte 7\nends\n S\n", "07"),
        // The directive, whatever macro has its name.
        (" macro db\n dw 0\n endm\ndb 6\n", "06"),
    ] {
        let program = format!(" opt --dirbol\n{program}");
        assert_eq!(hex(&program), bytes, "{program}");
    }
    assert!(built(" opt --dirbol\n opt reset\ndb 1\n").is_err());
}
