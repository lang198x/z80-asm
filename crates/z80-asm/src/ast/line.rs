//! Views of the file, its lines and their labels.

use lang198x_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use super::{Statement, child, child_nodes, children, token, view};
use crate::kinds;

view! {
    /// A whole source file, the root of every tree.
    SourceFile, kinds::SOURCE_FILE
}

impl SourceFile {
    /// Returns the file's lines, in order.
    pub fn lines(&self) -> impl Iterator<Item = Line> + use<> {
        children(&self.0)
    }
}

view! {
    /// One line of source: an optional label, an optional statement and an
    /// optional comment.
    Line, kinds::LINE
}

impl Line {
    /// Returns the line's label, if it has one.
    #[must_use]
    pub fn label(&self) -> Option<Label> {
        child(&self.0)
    }

    /// Returns the line's instruction, directive or macro call, if it has one.
    /// Where a dialect allows several statements on a line, this is the
    /// first.
    #[must_use]
    pub fn statement(&self) -> Option<Statement> {
        child(&self.0)
    }

    /// Returns every statement on the line, in order. A dialect such as
    /// SjASMPlus separates several with colons; in PasmoNext there is at most
    /// one.
    pub fn statements(&self) -> impl Iterator<Item = Statement> + use<> {
        children(&self.0)
    }

    /// Returns the line's comment, if it has one.
    #[must_use]
    pub fn comment(&self) -> Option<SyntaxToken> {
        token(&self.0, SyntaxKind::COMMENT)
    }

    /// Returns the parts of the line the parser could not read, each in an
    /// `ERROR` node.
    pub fn errors(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        child_nodes(&self.0).filter(|node| node.kind() == SyntaxKind::ERROR)
    }
}

view! {
    /// A label at the start of a line, such as `start:` or `count`.
    Label, kinds::LABEL
}

/// What SjASMPlus adds to a label's value, so that code can change the
/// instruction after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LabelOffset {
    /// This many bytes, 0 to 9: `label+1`.
    Bytes(u8),
    /// As many as put the label on the instruction's value: `label+*`.
    Value,
}

impl Label {
    /// Returns the label's name: a word, or the digits of a temporary
    /// label, such as SjASMPlus's `1`.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        token(&self.0, kinds::IDENT).or_else(|| token(&self.0, kinds::NUMBER))
    }

    /// Whether SjASMPlus's `!` comes before the name, so that the label does
    /// not become the one later `.local` names go under.
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        token(&self.0, kinds::BANG).is_some()
    }

    /// The offset SjASMPlus adds to the label's value, written straight after
    /// the name: `+` and one digit, or `+*`.
    #[must_use]
    pub fn offset(&self) -> Option<LabelOffset> {
        token(&self.0, kinds::PLUS)?;
        if token(&self.0, kinds::STAR).is_some() {
            return Some(LabelOffset::Value);
        }
        // A temporary label's name is a number too, so the offset is last.
        super::child_tokens(&self.0)
            .filter(|token| token.kind() == kinds::NUMBER)
            .last()
            .and_then(|digit| digit.text().parse().ok())
            .map(LabelOffset::Bytes)
    }

    /// Returns the colon after the name, if it was written.
    #[must_use]
    pub fn colon(&self) -> Option<SyntaxToken> {
        token(&self.0, kinds::COLON)
    }
}
