//! Names, as SjASMPlus 1.24.0 qualifies and finds them.
//!
//! A name a line defines is qualified by `ValidateLabel` in `tables.cpp`,
//! and a name a line uses is found by `SearchLabel` there, which tries
//! qualified forms in turn. Both read the line's [`Naming`]: the module,
//! the last plain label and the macro instance, which the runner keeps.

use super::Naming;

/// The module a `MODULE` line opens, if its name is one: a single word
/// without dots, as `dirMODULE` takes with `GetID`.
pub(crate) fn module_name(line: &crate::ast::Line) -> Option<String> {
    match line.statement() {
        Some(crate::ast::Statement::Directive(directive)) => module_named(&directive),
        _ => None,
    }
}

/// As [`module_name`], for the `MODULE` directive itself.
pub(crate) fn module_named(directive: &crate::ast::Directive) -> Option<String> {
    use crate::ast::View;
    let operands: Vec<_> = directive.operands().collect();
    let [only] = operands.as_slice() else {
        return None;
    };
    let text = only.syntax().text().trim().to_owned();
    let word = !text.is_empty()
        && !text.contains('.')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_?!@#".contains(c));
    word.then_some(text)
}

/// What a name a line defines becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Defined {
    /// The name as SjASMPlus's table holds it.
    pub(crate) name: String,
    /// Whether it becomes the last plain label, which later `.local`
    /// names are qualified under.
    pub(crate) moves_last: bool,
    /// Whether it is a local label.
    #[cfg_attr(not(feature = "ir"), allow(dead_code))]
    pub(crate) local: bool,
}

/// The parts of a written name, after `ValidateLabel` reads its prefixes.
struct Written<'a> {
    /// The name without its prefixes.
    bare: &'a str,
    /// `@`: not under the module.
    global: bool,
    /// `.`: under the last label, or the macro instance.
    local: bool,
    /// Whether the name is qualified under the macro instance.
    in_macro: bool,
    /// Whether the name may become the last label: not after `!`.
    sets_last: bool,
}

/// Reads `written`'s prefixes as `ValidateLabel` does; `defining` is its
/// `setNameSpace`, true for a name a line defines.
fn read<'a>(written: &'a str, naming: &Naming, defining: bool) -> Written<'a> {
    let mut name = written;
    let mut sets_last = defining;
    if let Some(rest) = name.strip_prefix('!') {
        sets_last = false;
        name = rest;
    }
    // `@.name` in a macro is a local under the last label, not the macro.
    let escapes_macro = sets_last && naming.macro_instance.is_some() && name.starts_with("@.");
    if escapes_macro {
        name = &name[1..];
    }
    let global = name.starts_with('@');
    let local = name.starts_with('.');
    if global || local {
        name = &name[1..];
    }
    Written {
        bare: name,
        global,
        local,
        in_macro: !escapes_macro && local && naming.macro_instance.is_some(),
        sets_last,
    }
}

/// The fully qualified name `ValidateLabel` builds for `parts`.
fn qualified(parts: &Written, naming: &Naming) -> String {
    let in_module = !parts.in_macro && !parts.global && !parts.local && !naming.module.is_empty();
    let mut name = String::new();
    if in_module {
        name.push_str(&naming.module);
        name.push('.');
    }
    if parts.in_macro {
        name.push_str(naming.macro_instance.as_deref().unwrap_or_default());
        name.push('>');
    } else if parts.local {
        name.push_str(&naming.last_label);
        name.push('.');
    }
    name.push_str(parts.bare);
    name
}

/// Whether `written` is a temporary label, digits alone, as `1` or `12`.
pub(crate) fn is_temporary(written: &str) -> bool {
    !written.is_empty() && written.bytes().all(|b| b.is_ascii_digit())
}

/// The name the `n`th definition of temporary label `number` is kept
/// under. The colon keeps it apart from any name a source can write.
fn temporary_name(number: &str, n: u32) -> String {
    format!("{number}:{n}")
}

/// What `written`, a name a line defines, becomes under `naming`. A
/// temporary label is the definition of its number the runner counted,
/// and never moves the last label.
pub(crate) fn definition(written: &str, naming: &Naming) -> Defined {
    if is_temporary(written) {
        let n = naming.temporary.get(written).copied().unwrap_or(0);
        return Defined {
            name: temporary_name(written, n),
            moves_last: false,
            local: false,
        };
    }
    let parts = read(written, naming, true);
    Defined {
        name: qualified(&parts, naming),
        moves_last: parts.sets_last && !parts.local,
        local: parts.local,
    }
}

/// As [`definition`], for the label at the start of a line, whose name is
/// `written`. `quiet` is whether `!` comes before it.
pub(crate) fn labelled(written: &str, quiet: bool, naming: &Naming) -> Defined {
    if quiet {
        definition(&format!("!{written}"), naming)
    } else {
        definition(written, naming)
    }
}

/// The full name of `written`, a label a line asks about without reading
/// its value, as `IFUSED` does: under the module, with no other tried.
pub(crate) fn reference(written: &str, naming: &Naming) -> String {
    qualified(&read(written, naming, false), naming)
}

/// The names `SearchLabel` tries for `written`, a name a line uses, in
/// order, and which of them it reports when none is defined.
#[cfg(feature = "ir")]
pub(crate) fn candidates(written: &str, naming: &Naming) -> (Vec<String>, usize) {
    let parts = read(written, naming, false);
    let full = qualified(&parts, naming);
    let mut tried = vec![full.clone()];
    if parts.in_macro {
        // Each outer instance in turn, then the last label.
        let mut rest = full.as_str();
        while let Some(at) = rest.find(['>', '.']) {
            let (sep, after) = (&rest[at..=at], &rest[at + 1..]);
            if sep == ">" {
                tried.push(format!("{}.{after}", naming.last_label));
                return (tried.clone(), tried.len() - 1);
            }
            rest = after;
            tried.push(rest.to_owned());
        }
    } else if !parts.global && !parts.local && !naming.module.is_empty() {
        // A plain name in a module may be a global one.
        tried.push(full[naming.module.len() + 1..].to_owned());
    }
    (tried, 0)
}

/// The name `SearchLabel` finds for `written`: the first candidate
/// `defined` holds, or the one SjASMPlus reports when none is.
#[cfg(feature = "ir")]
pub(crate) fn resolve(written: &str, naming: &Naming, defined: &dyn Fn(&str) -> bool) -> String {
    if let Some(name) = temporary_reference(written, naming) {
        return name;
    }
    let (tried, reported) = candidates(written, naming);
    tried
        .iter()
        .find(|name| defined(name))
        .unwrap_or(&tried[reported])
        .clone()
}

/// The definition a temporary label reference reaches, if `written` is
/// one: `1B` or `1_b` the latest `1` so far, the line's own included, and
/// `1F` or `1_f` the next.
#[cfg(feature = "ir")]
fn temporary_reference(written: &str, naming: &Naming) -> Option<String> {
    let digits = written.len()
        - written
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .len();
    let (number, rest) = written.split_at(digits);
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    let so_far = naming.temporary.get(number).copied().unwrap_or(0);
    let n = match rest {
        _ if digits == 0 => return None,
        "b" | "B" => so_far,
        "f" | "F" => so_far + 1,
        _ => return None,
    };
    Some(temporary_name(number, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naming(module: &str, last: &str, instance: Option<&str>) -> Naming {
        Naming {
            module: module.to_owned(),
            last_label: last.to_owned(),
            macro_instance: instance.map(str::to_owned),
            temporary: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn definitions_are_qualified_as_validate_label_builds_them() {
        let top = naming("", "main", None);
        let module = naming("game", "game.main", None);
        let in_macro = naming("game", "game.main", Some("3.1"));
        for (written, naming, name, moves_last) in [
            ("main", &top, "main", true),
            (".loop", &top, "main.loop", false),
            ("@far", &top, "far", true),
            ("!quiet", &top, "quiet", false),
            ("main", &module, "game.main", true),
            ("@far", &module, "far", true),
            (".loop", &module, "game.main.loop", false),
            ("x", &in_macro, "game.x", true),
            (".loc", &in_macro, "3.1>loc", false),
            ("@.loc", &in_macro, "game.main.loc", false),
        ] {
            assert_eq!(
                definition(written, naming),
                Defined {
                    name: name.to_owned(),
                    moves_last,
                    local: written.trim_start_matches('@').starts_with('.'),
                },
                "{written}"
            );
        }
    }

    #[cfg(feature = "ir")]
    #[test]
    fn references_try_what_search_label_tries() {
        let module = naming("game", "game.main", None);
        assert_eq!(
            candidates("x", &module),
            (vec!["game.x".to_owned(), "x".to_owned()], 0)
        );
        assert_eq!(candidates("@x", &module), (vec!["x".to_owned()], 0));
        assert_eq!(
            candidates(".l", &module),
            (vec!["game.main.l".to_owned()], 0)
        );
        let in_macro = naming("", "main", Some("3.1"));
        assert_eq!(
            candidates(".loc", &in_macro),
            (
                vec![
                    "3.1>loc".to_owned(),
                    "1>loc".to_owned(),
                    "main.loc".to_owned()
                ],
                2
            )
        );
    }

    #[cfg(feature = "ir")]
    #[test]
    fn a_reference_takes_the_first_defined_candidate() {
        let module = naming("foo", "foo._", None);
        // `qualified candidate shadows the global`: `foo.x` wins over `x`.
        assert_eq!(
            resolve("x", &module, &|n| n == "foo.x" || n == "x"),
            "foo.x"
        );
        // `reference falls back to the global`.
        assert_eq!(resolve("x", &module, &|n| n == "x"), "x");
        // Neither defined: SjASMPlus reports the qualified name.
        assert_eq!(resolve("x", &module, &|_| false), "foo.x");
    }
}
