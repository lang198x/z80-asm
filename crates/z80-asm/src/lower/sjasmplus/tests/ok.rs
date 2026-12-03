//! `-ok` in a line's comment, which silences one of SjASMPlus's named
//! warnings, against what SjASMPlus 1.24.0 printed for each line.

use super::*;

fn none() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[test]
fn a_named_warning_then_ok_silences_it() {
    assert_eq!(warned(" out (c),0 ; out0-ok"), none());
    assert_eq!(warned(" db 1.5 // decimaln-ok"), none());
    assert_eq!(warned(" db 1.5 ;; decimaln-ok"), none());
    assert_eq!(warned(" block 2,1,2,3 ; shortblock-ok"), none());
    // Anywhere in the comment, inside other words too.
    assert_eq!(warned(" db 1.5 ; xdecimaln-okay"), none());
    assert_eq!(warned(" db \"\",1.5; emptystr-ok decimaln-ok"), none());
    assert_eq!(warned("x: db 1.5 ; decimaln-ok"), none());
    // A `;` in a string starts no comment.
    assert_eq!(warned(" db \"a;b\",1.5 ; decimaln-ok"), none());
}

#[test]
fn only_that_warning_in_that_case_from_a_line_comment() {
    let decimal = "decimal part is ignored: 1.5".to_owned();
    assert_eq!(warned(" db 1.5 ; decimaln-OK"), Ok(vec![decimal.clone()]));
    assert_eq!(
        warned(" db 1.5 /* decimaln-ok */"),
        Ok(vec![decimal.clone()])
    );
    assert_eq!(
        warned(" out (c),0 ; out0"),
        Ok(vec![
            "'out (c),0' is unstable, on CMOS based chips it does `out (c),255`".to_owned()
        ])
    );
    assert_eq!(
        warned(" db 1.5,\"\"; decimaln-ok"),
        Ok(vec!["empty string: \"\"".to_owned()])
    );
    // A warning SjASMPlus gives no name is never silenced.
    assert_eq!(
        warned(" dw \"\"; emptystr-ok"),
        Ok(vec![
            "Empty string literal converted to value 0!: \"\"".to_owned()
        ])
    );
    assert_eq!(
        warned(" org $10000 ; ok"),
        Ok(vec![
            "value 0x10000 is truncated to 16bit value: 0x0000".to_owned()
        ])
    );
}

#[test]
fn only_the_last_statement_on_a_line_has_its_comment() {
    let decimal = |n: &str| format!("decimal part is ignored: {n}");
    assert_eq!(warned(" nop : db 1.5 ; decimaln-ok"), none());
    assert_eq!(
        warned(" db 1.5 : db 2.5 ; decimaln-ok"),
        Ok(vec![decimal("1.5")])
    );
    assert_eq!(
        warned(" db 1.5 : db 2.5 : db 3.5 ; decimaln-ok"),
        Ok(vec![decimal("1.5"), decimal("2.5")])
    );
}

#[test]
fn a_macros_lines_keep_their_own_comments() {
    let decimal = "decimal part is ignored: 1.5".to_owned();
    assert_eq!(
        warned(" macro m\n db 1.5\n endm\n m\n m ; decimaln-ok"),
        Ok(vec![decimal.clone(), decimal])
    );
    assert_eq!(warned(" macro m\n db 1.5 ; decimaln-ok\n endm\n m"), none());
}

#[test]
fn fake_alone_silences_a_fake_instruction() {
    assert_eq!(warned(" OPT --syntax=f\n ld bc,de ; fake"), none());
    assert_eq!(warned(" OPT --syntax=f\n ld bc,de ; fakery"), none());
    assert_eq!(
        warned(" OPT --syntax=f\n ld bc,de"),
        Ok(vec!["Fake instruction: ld bc,de".to_owned()])
    );
}
