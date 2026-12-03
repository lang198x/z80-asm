//! The warnings the runner gives, against what SjASMPlus 1.24.0 printed
//! for each measured program.

use super::*;

fn warned(text: &str) -> Vec<String> {
    let run = assemble(text);
    assert!(run.problems.is_empty(), "{text:?}: {:?}", run.problems);
    run.warnings
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn opt_pop_with_nothing_pushed_and_push_after_reset() {
    assert_eq!(
        warned(" opt pop\n nop\n"),
        ["[OPT] no previous syntax found"]
    );
    assert_eq!(
        warned(" opt reset push\n nop\n"),
        ["[OPT] pushing syntax status after reset"]
    );
    assert_eq!(warned(" opt push\n opt pop\n opt push reset\n"), none());
}

#[test]
fn undefine_of_a_name_no_define_made() {
    assert_eq!(
        warned(" undefine foo ; x\n"),
        ["[UNDEFINE] Identifier not found: foo"]
    );
    assert_eq!(warned(" define foo 1\n undefine foo\n"), none());
}

#[test]
fn endm_ending_a_repeat() {
    let endm = "ENDM used as DUP/REPT block terminator, this is deprecated (and bugged when \
                used inside macro), change to EDUP or ENDR";
    assert_eq!(warned(" dup 2\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" rept 2\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" while 0\n nop\n endm\n"), [endm]);
    assert_eq!(warned(" dup 2\n nop\n edup\n"), none());
    // The outer body's read passes the inner `ENDM`, and each run of the
    // inner repeat reads its body again: 1 + 3, and 2 + 2 * 3.
    assert_eq!(warned(" dup 3\n dup 1\n nop\n endm\n edup\n").len(), 4);
    assert_eq!(
        warned(" dup 2\n dup 1\n dup 1\n nop\n endm\n endm\n edup\n").len(),
        8
    );
    assert_eq!(warned(" dup 0\n nop\n endm\n"), [endm]);
}

#[test]
fn a_module_left_open_when_the_source_ends() {
    assert_eq!(
        warned(" module foo\n nop\n"),
        ["ENDMODULE missing for module: foo"]
    );
    assert_eq!(
        warned(" module a\n module b\n nop\n"),
        ["ENDMODULE missing for module: a.b"]
    );
    assert_eq!(
        warned(" module a\n module b\n nop\n endmodule\n"),
        ["ENDMODULE missing for module: a"]
    );
    assert_eq!(warned(" module a\n nop\n endmodule\n"), none());
}
