//! SjASMPlus 1.24.0's structures, as its `CStructure` keeps them: what
//! `STRUCT` to `ENDS` records, and how an initialiser fills an instance.
//!
//! The runner records each structure as it reads its body, evaluating each
//! member's default then, as SjASMPlus does. Structures last one pass:
//! SjASMPlus empties its table before each, so an instance above its
//! `STRUCT` is never one.

use std::rc::Rc;

use lang198x_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use super::{Moved, text};
use crate::ast::{Expr, Operand, View};
use crate::kinds;

/// What a line the runner hands over does with a structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Use {
    /// The line is the `ENDS` that ends its definition, which defines its
    /// name as its size and each member label as its offset.
    Defined(Rc<Structure>),
    /// The line makes an instance of it.
    Instance(Rc<Structure>),
}

/// A structure `STRUCT` to `ENDS` defined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Structure {
    /// Its name, under the module or label it was defined in.
    pub(crate) name: String,
    /// Each member label, with the path through any structure it embeds,
    /// such as `hb.x0`, and its offset.
    pub(crate) labels: Vec<(String, i64)>,
    /// Its members, with the edges of each structure it embeds.
    pub(crate) members: Vec<Member>,
    /// The largest `ALIGN` its definition used, or 0.
    pub(crate) max_alignment: i64,
}

impl Structure {
    /// An empty structure named `name`. An offset starts it with a block
    /// of that many bytes, skipped rather than filled.
    pub(crate) fn new(name: String, offset: i64) -> Self {
        let mut structure = Self {
            name,
            labels: Vec::new(),
            members: Vec::new(),
            max_alignment: 0,
        };
        if offset != 0 {
            structure.members.push(Member::Block {
                len: offset,
                fill: None,
            });
        }
        structure
    }

    /// Its size in bytes so far: SjASMPlus's `noffset`.
    pub(crate) fn size(&self) -> i64 {
        self.members.iter().map(Member::len).sum()
    }
}

/// A member of a structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Member {
    /// `BLOCK`, `DS` or `#`, or the bytes `ALIGN` skips: `len` bytes of
    /// `fill`, or skipped, which a raw file holds as zeros.
    Block {
        /// How many bytes.
        len: i64,
        /// The byte, or `None` to skip them.
        fill: Option<u8>,
    },
    /// A value an initialiser may give: `BYTE`, `WORD`, `D24` or `DWORD`.
    Value {
        /// How many bytes it takes.
        width: Width,
        /// What it holds when an instance gives no value.
        default: i64,
        /// How that moves with a relocated block, if it does.
        moves: Option<Moved>,
    },
    /// `TEXT`: bytes an instance takes as they are.
    Text(Vec<u8>),
    /// Where an embedded structure's members start. An initialiser may
    /// group them in braces.
    Open,
    /// Where they end.
    Close,
}

impl Member {
    /// How many bytes it takes.
    pub(crate) fn len(&self) -> i64 {
        match self {
            Self::Block { len, .. } => *len,
            Self::Value { width, .. } => width.bytes(),
            Self::Text(bytes) => i64::try_from(bytes.len()).unwrap_or(i64::MAX),
            Self::Open | Self::Close => 0,
        }
    }
}

/// How wide a value member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    /// `BYTE`, `DB` or `DEFB`.
    Byte,
    /// `WORD`, `DW` or `DEFW`.
    Word,
    /// `D24`.
    D24,
    /// `DWORD`, `DD` or `DEFD`.
    Dword,
}

impl Width {
    /// How many bytes it takes.
    pub(crate) const fn bytes(self) -> i64 {
        match self {
            Self::Byte => 1,
            Self::Word => 2,
            Self::D24 => 3,
            Self::Dword => 4,
        }
    }
}

/// A piece of an initialiser, as SjASMPlus's reader meets it.
#[derive(Debug, Clone)]
pub(crate) enum Element {
    /// `{`.
    Open,
    /// `}`.
    Close,
    /// `,`.
    Comma,
    /// The end of a line, inside braces: a comma never reaches past it.
    Newline,
    /// A value.
    Value(Expr),
    /// `=`, which no value starts with: before an address in place of an
    /// initialiser.
    Equals,
    /// Anything else, which no value starts with.
    Other,
}

/// Whether an instance with `elements` has an address after `=`.
pub(crate) fn is_placed(elements: &[Element]) -> bool {
    matches!(elements.first(), Some(Element::Equals))
}

/// The name a structure instance uses, as written, with any `@`, and its
/// initialiser's pieces. Returns `None` if `node` is not an instance.
pub(crate) fn instance(node: &SyntaxNode) -> Option<(String, Vec<Element>)> {
    let node = node.descendants().find_map(|element| match element {
        SyntaxElement::Node(node) if node.kind() == kinds::STRUCT_INSTANCE => Some(node),
        _ => None,
    })?;
    let mut name = None;
    let mut elements = Vec::new();
    for child in node.children() {
        match child {
            SyntaxElement::Token(token) if name.is_none() => {
                name = Some(token.text().to_owned());
            }
            SyntaxElement::Token(token) => match token.kind() {
                kinds::L_BRACE => elements.push(Element::Open),
                kinds::R_BRACE => elements.push(Element::Close),
                kinds::COMMA => elements.push(Element::Comma),
                kinds::EQ => elements.push(Element::Equals),
                SyntaxKind::NEWLINE => elements.push(Element::Newline),
                SyntaxKind::WHITESPACE | SyntaxKind::COMMENT => {}
                _ => elements.push(Element::Other),
            },
            SyntaxElement::Node(child) => {
                let expr = Operand::cast(child).and_then(|operand| operand.expr());
                elements.push(expr.map_or(Element::Other, Element::Value));
            }
            _ => {}
        }
    }
    Some((name?, elements))
}

/// A member as an initialiser filled it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Filled<V> {
    /// A block, as the structure has it.
    Block {
        /// How many bytes.
        len: i64,
        /// The byte, or `None` to skip them.
        fill: Option<u8>,
    },
    /// A value member, with the initialiser's value or its default.
    Value {
        /// How many bytes it takes.
        width: Width,
        /// The value.
        value: V,
    },
    /// `TEXT`, with each byte's value.
    Text(Vec<V>),
    /// An embedded structure's start.
    Open,
    /// Its end.
    Close,
}

/// What an initialiser gave a structure's members, and the problems
/// SjASMPlus reports with it.
pub(crate) struct Fill<V> {
    /// Each member, in order.
    pub(crate) members: Vec<Filled<V>>,
    /// Each problem's message.
    pub(crate) problems: Vec<String>,
}

/// The bytes given to a `TEXT` member of `len` bytes in the braces at `at`,
/// as `GetStructText` reads them: strings and values, each after a comma.
/// Moves `at` past them. Returns `None` if no brace is there.
pub(crate) fn text_given<V>(
    elements: &[Element],
    at: &mut usize,
    len: usize,
    mut value: impl FnMut(&Expr) -> V,
    byte: impl Fn(u8) -> V,
    problems: &mut Vec<String>,
) -> Option<Vec<V>> {
    if !matches!(elements.get(*at), Some(Element::Open)) {
        return None;
    }
    *at += 1;
    let past_lines = |at: &mut usize| {
        while matches!(elements.get(*at), Some(Element::Newline)) {
            *at += 1;
        }
    };
    let mut given = Vec::new();
    loop {
        past_lines(at);
        let expr = match elements.get(*at) {
            None | Some(Element::Close) => break,
            Some(Element::Value(expr)) => expr,
            Some(_) => {
                problems.push("Syntax error".to_owned());
                break;
            }
        };
        let read = match string(expr) {
            Some(bytes) => bytes.into_iter().map(&byte).collect(),
            None => vec![value(expr)],
        };
        if given.len() + read.len() > len {
            problems.push("Maximum length of struct text reached. Values over".to_owned());
            break;
        }
        given.extend(read);
        *at += 1;
        if !matches!(elements.get(*at), Some(Element::Comma)) {
            break;
        }
        *at += 1;
    }
    past_lines(at);
    if matches!(elements.get(*at), Some(Element::Close)) {
        *at += 1;
    } else if problems.is_empty() {
        problems.push("TEXT field value must be enclosed in curly braces, missing '}'".to_owned());
    }
    Some(given)
}

/// The bytes of `expr` if it is a string and nothing more.
fn string(expr: &Expr) -> Option<Vec<u8>> {
    let mut tokens = expr
        .syntax()
        .descendants()
        .filter_map(|element| match element {
            SyntaxElement::Token(token)
                if !matches!(token.kind(), SyntaxKind::WHITESPACE | SyntaxKind::COMMENT) =>
            {
                Some(token)
            }
            _ => None,
        });
    let first = tokens.next().filter(|t| t.kind() == kinds::STRING)?;
    if tokens.next().is_some() {
        return None;
    }
    text::bytes(first.text())
}

/// Fills `members` from `elements`, as `CStructure::emitmembs` and
/// `CopyMembers` read an initialiser. `value` reads a value for a member of
/// a width; `default` gives a member's default. A value is read wherever a
/// member wants one and something other than `{` follows; anything else,
/// such as a comma or `}`, leaves the default and is read by what comes
/// next. A comma after a value is passed over, but not one on a later line.
///
/// A `TEXT` member takes bytes only from braces of its own. Those it isn't
/// given keep their defaults.
///
/// `copying` is for a structure embedded in a definition, which
/// `CopyMembers` reads: after an embedded structure's members, it passes a
/// comma only after their `}`, where `emitmembs` passes one either way.
pub(crate) fn fill<V>(
    members: &[Member],
    elements: &[Element],
    copying: bool,
    mut value: impl FnMut(&Expr, Width) -> V,
    default: impl Fn(i64, Width, Option<Moved>) -> V,
) -> Fill<V> {
    let mut filled = Vec::new();
    let mut problems = Vec::new();
    let mut at = 0;
    let mut depth = 0usize;
    if matches!(elements.first(), Some(Element::Open)) {
        depth += 1;
        at += 1;
    }
    let mut index = 0;
    // Whether the member after `index` wants a comma passed over.
    let comma_follows = |index: usize| {
        members
            .get(index + 1)
            .is_some_and(|next| *next != Member::Close)
    };
    while index < members.len() || depth > 0 {
        if depth > 0 {
            while matches!(elements.get(at), Some(Element::Newline)) {
                at += 1;
            }
            if at >= elements.len() {
                break;
            }
        }
        let Some(member) = members.get(index) else {
            if !matches!(elements.get(at), Some(Element::Close)) {
                break;
            }
            at += 1;
            depth -= 1;
            continue;
        };
        match member {
            Member::Block { len, fill } => filled.push(Filled::Block {
                len: *len,
                fill: *fill,
            }),
            Member::Value {
                width,
                default: d,
                moves,
            } => {
                let given = match elements.get(at) {
                    Some(Element::Value(expr)) => {
                        at += 1;
                        value(expr, *width)
                    }
                    _ => default(*d, *width, *moves),
                };
                filled.push(Filled::Value {
                    width: *width,
                    value: given,
                });
                if comma_follows(index) && matches!(elements.get(at), Some(Element::Comma)) {
                    at += 1;
                }
            }
            Member::Text(bytes) => {
                let byte = |byte: u8| default(i64::from(byte), Width::Byte, None);
                let mut text = text_given(
                    elements,
                    &mut at,
                    bytes.len(),
                    |expr| value(expr, Width::Byte),
                    byte,
                    &mut problems,
                )
                .unwrap_or_default();
                text.extend(bytes.iter().skip(text.len()).copied().map(byte));
                filled.push(Filled::Text(text));
                if comma_follows(index) && matches!(elements.get(at), Some(Element::Comma)) {
                    at += 1;
                }
            }
            Member::Open => {
                if matches!(elements.get(at), Some(Element::Open)) {
                    depth += 1;
                    at += 1;
                }
                filled.push(Filled::Open);
            }
            Member::Close => {
                let closed = depth > 0 && matches!(elements.get(at), Some(Element::Close));
                if closed {
                    depth -= 1;
                    at += 1;
                }
                if (closed || !copying)
                    && comma_follows(index)
                    && matches!(elements.get(at), Some(Element::Comma))
                {
                    at += 1;
                }
                filled.push(Filled::Close);
            }
        }
        index += 1;
    }
    if depth > 0 {
        problems.push("closing } missing".to_owned());
    }
    if at < elements.len() {
        problems.push("[STRUCT] Syntax error - too many arguments?".to_owned());
    }
    Fill {
        members: filled,
        problems,
    }
}

#[cfg(test)]
mod tests;
