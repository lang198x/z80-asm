//! Initialisers, filled as SjASMPlus 1.24.0 filled the measured probes.

use super::*;
use crate::Profile;
use crate::parser::{Known, parse_known};

/// `x0`, `x1`, `y0` and `y1`, bytes defaulting to 0, 0, 1 and 0.
fn hitbox() -> Vec<Member> {
    [0, 0, 1, 0]
        .into_iter()
        .map(|default| Member::Value {
            width: Width::Byte,
            default,
            moves: None,
        })
        .collect()
}

/// `h`, then an embedded `In` of `p` and `q`, then `t`: defaults 1, 5, 6
/// and 9.
fn out() -> Vec<Member> {
    let byte = |default| Member::Value {
        width: Width::Byte,
        default,
        moves: None,
    };
    vec![
        byte(1),
        Member::Open,
        byte(5),
        byte(6),
        Member::Close,
        byte(9),
    ]
}

/// The pieces of `initialiser`, after an instance of the structure `S`.
fn elements(initialiser: &str) -> Vec<Element> {
    let mut known = Known::default();
    known.structs.insert("S".to_owned());
    let text = format!("a S {initialiser}\n");
    let split = parse_known(&text, Profile::SJASMPLUS_1_24_0, &mut known).expect("parses");
    instance(&split.tree.root()).expect("an instance").1
}

/// Each value member's value, as written or as its default, and the
/// problems.
fn filled(members: &[Member], initialiser: &str) -> (Vec<String>, Vec<String>) {
    let fill = fill(
        members,
        &elements(initialiser),
        false,
        |expr, _| expr.syntax().text().trim().to_owned(),
        |default, _, _| default.to_string(),
    );
    let values = fill
        .members
        .into_iter()
        .filter_map(|member| match member {
            Filled::Value { value, .. } => Some(value),
            _ => None,
        })
        .collect();
    (values, fill.problems)
}

fn values(members: &[Member], initialiser: &str) -> Vec<String> {
    let (values, problems) = filled(members, initialiser);
    assert!(problems.is_empty(), "{initialiser}: {problems:?}");
    values
}

#[test]
fn values_fill_members_in_order_and_gaps_keep_defaults() {
    let hitbox = hitbox();
    assert_eq!(
        values(&hitbox, "{ $02, $0e, $00, $07 }"),
        ["$02", "$0e", "$00", "$07"]
    );
    assert_eq!(values(&hitbox, ""), ["0", "0", "1", "0"]);
    assert_eq!(values(&hitbox, "{ $11, $22 }"), ["$11", "$22", "1", "0"]);
    assert_eq!(values(&hitbox, "{ , $33 }"), ["0", "$33", "1", "0"]);
    assert_eq!(values(&hitbox, "{ }"), ["0", "0", "1", "0"]);
    assert_eq!(values(&hitbox, "{ $11, }"), ["$11", "0", "1", "0"]);
    assert_eq!(values(&hitbox, "$2, $d, $0, $7"), ["$2", "$d", "$0", "$7"]);
    assert_eq!(values(&hitbox, ", $33"), ["0", "$33", "1", "0"]);
}

#[test]
fn braces_read_on_across_lines_but_a_comma_never_does() {
    let hitbox = hitbox();
    assert_eq!(
        values(&hitbox, "{ $11, $22, ; x0, x1\n $33, $44 } ; y0, y1"),
        ["$11", "$22", "$33", "$44"]
    );
    assert_eq!(
        values(&hitbox, "{ $11\n $22 $33,\n $44 }"),
        ["$11", "$22", "$33", "$44"]
    );
    // The comma starting the second line is not the first value's: the
    // second member finds it, keeps its default, and the third passes it.
    assert_eq!(values(&hitbox, "{ $11\n , $22 }"), ["$11", "0", "$22", "0"]);
}

#[test]
fn an_embedded_structure_takes_a_group_or_its_values_in_line() {
    let out = out();
    let cases = [
        ("{ $11, {$22, $33}, $44 }", ["$11", "$22", "$33", "$44"]),
        ("{ $11, $22, $33, $44 }", ["$11", "$22", "$33", "$44"]),
        ("{ $11, {$22}, $44 }", ["$11", "$22", "6", "$44"]),
        ("{ $11, {}, $44 }", ["$11", "5", "6", "$44"]),
        ("{ $11, {,$33}, $44 }", ["$11", "5", "$33", "$44"]),
        ("{ {$22}, $44 }", ["1", "$22", "6", "$44"]),
        ("$11, {$22, $33}, $44", ["$11", "$22", "$33", "$44"]),
        ("{\n $11,\n {$22,\n $33}\n}", ["$11", "$22", "$33", "9"]),
    ];
    for (initialiser, expected) in cases {
        assert_eq!(values(&out, initialiser), expected, "{initialiser}");
    }
}

#[test]
fn unclosed_braces_and_extra_values_are_refused() {
    let hitbox = hitbox();
    let (_, problems) = filled(&hitbox, "{ 1, 2, 3, 4, 5 }");
    assert!(
        problems.contains(&"closing } missing".to_owned()),
        "{problems:?}"
    );
    let (_, problems) = filled(&hitbox, "1, 2, 3, 4, 5");
    assert_eq!(problems, ["[STRUCT] Syntax error - too many arguments?"]);
    // The members after the end are not filled at all, as `emitmembs`
    // stops when the text runs out.
    let (values, problems) = filled(&hitbox, "{ 1");
    assert_eq!(values, ["1"]);
    assert_eq!(problems, ["closing } missing"]);
}

#[test]
fn text_takes_bytes_only_from_its_own_braces() {
    let members = [
        Member::Text(vec![1, 2, 3]),
        Member::Value {
            width: Width::Byte,
            default: 7,
            moves: None,
        },
    ];
    let given = |initialiser: &str| {
        let fill = fill(
            &members,
            &elements(initialiser),
            false,
            |expr, _| expr.syntax().text().trim().to_owned(),
            |default, _, _| default.to_string(),
        );
        let bytes = match &fill.members[0] {
            Filled::Text(bytes) => bytes.join(" "),
            other => panic!("{other:?}"),
        };
        let value = match fill.members.get(1) {
            Some(Filled::Value { value, .. }) => value.clone(),
            _ => String::new(),
        };
        (bytes, value, fill.problems)
    };
    for (initialiser, bytes, value) in [
        ("{ {9}, 3 }", "9 2 3", "3"),
        ("{ {'a', x+1} }", "97 x+1 3", "7"),
        ("{ {\"ab\"|1,\n5}, 3 }", "\"ab\"|1 5 3", "3"),
        ("{ {}, 3 }", "1 2 3", "3"),
        (", 3", "1 2 3", "3"),
        ("{9}", "1 2 3", "9"),
    ] {
        let expected = (bytes.to_owned(), value.to_owned(), Vec::new());
        assert_eq!(given(initialiser), expected, "{initialiser}");
    }
    for (initialiser, problem) in [
        (
            "{ {\"abcd\"} }",
            "Maximum length of struct text reached. Values over",
        ),
        (
            "{ {1 2} }",
            "TEXT field value must be enclosed in curly braces, missing '}'",
        ),
    ] {
        let problems = given(initialiser).2;
        assert_eq!(problems.first().map(String::as_str), Some(problem));
    }
}

#[test]
fn sizes_follow_the_widths() {
    let structure = Structure {
        name: "S".to_owned(),
        labels: Vec::new(),
        members: vec![
            Member::Block { len: 2, fill: None },
            Member::Value {
                width: Width::D24,
                default: 0,
                moves: None,
            },
            Member::Text(vec![0; 3]),
            Member::Open,
            Member::Value {
                width: Width::Dword,
                default: 0,
                moves: None,
            },
            Member::Close,
        ],
        max_alignment: 0,
    };
    assert_eq!(structure.size(), 12);
    assert_eq!(Structure::new("T".to_owned(), 4).size(), 4);
}

#[test]
fn an_address_after_equals_is_one_value() {
    let found = elements("= $1234");
    assert!(
        matches!(found.as_slice(), [Element::Equals, Element::Value(_)]),
        "{found:?}"
    );
}
