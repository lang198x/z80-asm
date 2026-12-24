//! Expressions, with SjASMPlus 1.24.0's meaning.
//!
//! SjASMPlus computes in 32-bit signed integers. Every result keeps 32 bits
//! and is read as signed, so comparisons are signed and `$FFFFFFFF < 1` is
//! true; true is -1. `!` and `NOT` are logical, `~` is bitwise, `>>` and
//! `SHR` shift arithmetically and `>>>` logically, a shift count is taken
//! modulo 32, `/` and `%` truncate toward zero and refuse zero, and `<?` and
//! `>?` are the smaller and the larger. There is no `?:`. A string is its
//! bytes packed into a number, as `text.rs` reads them. Each was measured on
//! SjASMPlus 1.24.0, as `measured_sjasmplus.rs` records.
//!
//! The IR computes in 64 bits, so each result here is wrapped to 32 and
//! sign-extended.

use asm198x_ir::{BinOp, Expr as Ir};

use crate::ast::{self, View};
use crate::kinds;
use crate::lexer::number_value;
use crate::lower::expr::{Known, Place, Problem};
use crate::profile::Profile;

/// Lowers `expr` to an IR expression whose value is the one SjASMPlus gives
/// it, a 32-bit signed integer.
pub(crate) fn lower(expr: &ast::Expr, profile: &Profile, known: &dyn Known) -> Result<Ir, Problem> {
    Lowering { profile, known }.expr(expr)
}

/// Lowers `expr` read after a `-`, as an index displacement is: the minus
/// binds to the first term only, so `(ix-3+1)` is -2.
pub(crate) fn lower_negated(
    expr: &ast::Expr,
    profile: &Profile,
    known: &dyn Known,
) -> Result<Ir, Problem> {
    Lowering { profile, known }.negated(expr)
}

struct Lowering<'a> {
    profile: &'a Profile,
    known: &'a dyn Known,
}

impl Lowering<'_> {
    fn expr(&self, expr: &ast::Expr) -> Result<Ir, Problem> {
        let missing = || Problem::at(expr, "this expression is incomplete");
        match expr {
            ast::Expr::Literal(literal) if literal.syntax().kind() == kinds::PAGE_EXPR => {
                self.place(literal)
            }
            ast::Expr::Literal(literal) if literal.syntax().kind() == kinds::SIZE_EXPR => {
                self.size(literal)
            }
            ast::Expr::Literal(literal) if literal.syntax().kind() == kinds::MEM_READ => {
                self.memory(literal)
            }
            ast::Expr::Literal(literal) => self.literal(literal),
            ast::Expr::Name(name) => {
                // `?name` is `name`.
                let token = name_token(name).ok_or_else(missing)?;
                let text = token.text();
                // In an expression SjASMPlus reads any word as a name, a
                // register's or an instruction's included: `A EQU B+1` and
                // `dw nop` use labels named so, and `8 MOD MOD` is 8 mod
                // the label `MOD`.
                let grammar = &self.profile.grammar;
                let name = self.known.resolve(&grammar.name(text));
                self.known.uses(&name);
                Ok(Ir::Sym(name))
            }
            ast::Expr::Paren(paren) => self.expr(&paren.expr().ok_or_else(missing)?),
            ast::Expr::Unary(unary) => {
                let written = unary.operand().ok_or_else(missing)?;
                let op = upper(unary.op()).ok_or_else(missing)?;
                // A value `NOREL` marks does not move with a relocated
                // block, so it is fixed as the line is read.
                if op == "NOREL" && self.known.place(Place::Relocating).is_some() {
                    return self.now(&written).map(Ir::Num);
                }
                let operand = self.expr(&written)?;
                Ok(match op.as_str() {
                    "-" => wrap(Ir::Neg(Box::new(operand))),
                    "+" | "NOREL" => operand,
                    "~" => Ir::BitNot(Box::new(operand)),
                    "!" | "NOT" => truth(Ir::LogNot(Box::new(operand))),
                    "HIGH" => Ir::Hi(Box::new(operand)),
                    "LOW" => Ir::Lo(Box::new(operand)),
                    // `abs` of the most negative number is itself.
                    "ABS" => wrap(bin(
                        BinOp::Mul,
                        operand.clone(),
                        bin(
                            BinOp::Sub,
                            Ir::Num(1),
                            bin(BinOp::Mul, Ir::Num(2), bin(BinOp::Lt, operand, Ir::Num(0))),
                        ),
                    )),
                    "U16" => bin(BinOp::And, operand, Ir::Num(0xFFFF)),
                    "PAIR" => {
                        let lo = pair_low(unary).ok_or_else(missing)?;
                        let lo = self.expr(&lo)?;
                        bin(
                            BinOp::Or,
                            bin(
                                BinOp::Shl,
                                bin(BinOp::And, operand, Ir::Num(0xFF)),
                                Ir::Num(8),
                            ),
                            bin(BinOp::And, lo, Ir::Num(0xFF)),
                        )
                    }
                    other => return Err(Problem::at(unary, format!("`{other}` is not lowered"))),
                })
            }
            ast::Expr::Binary(binary) => {
                let lhs = self.expr(&binary.lhs().ok_or_else(missing)?)?;
                let rhs = self.expr(&binary.rhs().ok_or_else(missing)?)?;
                self.binary(binary, lhs, rhs)
            }
            ast::Expr::Conditional(cond) => Err(Problem::at(cond, "SjASMPlus has no `?:`")),
            // `EXIST name` is -1 where the name is defined, here or in an
            // earlier pass, and 0 where it is not.
            ast::Expr::Defined(defined) => {
                let name = defined.name().ok_or_else(missing)?;
                let token = name_token(&name).ok_or_else(missing)?;
                let name = self.known.resolve(&self.profile.grammar.name(token.text()));
                Ok(Ir::Num(if self.known.defined(&name) { -1 } else { 0 }))
            }
            ast::Expr::Nul(nul) => Err(Problem::not_yet(
                nul,
                "`NUL` is not lowered yet (Lang198x's SjASMPlus front end)",
            )),
            ast::Expr::GetBank(bank) => Err(Problem::not_yet(
                bank,
                "`??` is not lowered yet (Lang198x's SjASMPlus front end)",
            )),
        }
    }

    /// `{address}` or `{b address}`: a word or a byte of the device's
    /// memory, read as the line is.
    fn memory(&self, read: &ast::Literal) -> Result<Ir, Problem> {
        let written = || read.syntax().text().to_string();
        let place = |address, bytes| self.known.place(Place::Memory { address, bytes });
        if place(0, 1).is_none() {
            // `DEFDEVICE` may make the device further down.
            if !self.known.last_pass() {
                return Ok(Ir::Num(0));
            }
            return Err(Problem::at(read, format!("Syntax error: {}", written())));
        }
        let address = read
            .syntax()
            .children()
            .filter_map(|child| child.into_node())
            .find_map(ast::Expr::cast)
            .ok_or_else(|| Problem::at(read, "this expression is incomplete"))?;
        let byte = read
            .syntax()
            .children()
            .any(|child| child.kind() == kinds::IDENT);
        let address = self.now(&address)?;
        let bytes = if byte { 1 } else { 2 };
        u16::try_from(address)
            .ok()
            .filter(|&address| byte || address < 0xFFFF)
            .and_then(|address| place(address, bytes))
            .map(Ir::Num)
            .ok_or_else(|| {
                let range = "Address in {..} must fetch bytes from 0x0000..0xFFFF range";
                Problem::at(read, format!("{range}: {}", written()))
            })
    }

    /// The value of `expr` as the line is read. A name not defined is 0
    /// before the last pass.
    fn now(&self, expr: &ast::Expr) -> Result<i64, Problem> {
        let last = self.known.last_pass();
        let missing = std::cell::RefCell::new(None);
        let value = |name: &str| {
            let value = self.known.value(name);
            if value.is_none() {
                missing.borrow_mut().get_or_insert_with(|| name.to_owned());
            }
            value.or((!last).then_some(0))
        };
        let ir = self.expr(expr)?;
        let fold = |rhs: &Ir| rhs.eval_with(&value, self.known.pc(), 0).ok();
        let (ir, divided) = zero_divisions(&ir, &fold);
        if divided && last {
            return Err(Problem::at(expr, "Division by zero"));
        }
        ir.eval_with(&value, self.known.pc(), 0)
            .map_err(|error| match missing.take() {
                Some(name) => Problem::at(expr, format!("Label not found: {name}")),
                None => Problem::at(expr, error.message),
            })
    }

    /// `SIZEOF name`: how many bytes the label has, fixed as the line is
    /// read, as SjASMPlus's is.
    fn size(&self, size: &ast::Literal) -> Result<Ir, Problem> {
        let written = size
            .syntax()
            .children()
            .filter_map(|child| child.into_node())
            .find_map(ast::NameRef::cast)
            .as_ref()
            .and_then(name_token)
            .ok_or_else(|| Problem::at(size, "this expression is incomplete"))?;
        let name = self
            .known
            .resolve(&self.profile.grammar.name(written.text()));
        self.known.uses(&name);
        match self.known.place(Place::LabelSize(&name)) {
            Some(size) => Ok(Ir::Num(size)),
            None if self.known.last_pass() => {
                Err(Problem::at(size, format!("Label not found: {name}")))
            }
            None => Ok(Ir::Num(0)),
        }
    }

    /// `$$`, `$$$` or `$$$$`, alone or before a label. The value is fixed as
    /// the line is read, as SjASMPlus's is.
    fn place(&self, literal: &ast::Literal) -> Result<Ir, Problem> {
        let text = literal.syntax().text().to_string();
        let written = text.trim_start_matches('$');
        let dollars = text.len() - written.len();
        if written.is_empty() {
            let place = match dollars {
                2 => Place::Page,
                3 => Place::Address,
                _ => Place::PhysicalPage,
            };
            // Where there is no such place, SjASMPlus reads `$` and stops.
            // A page is let through until the last pass, as `DEFDEVICE` may
            // make the device further down.
            let early = dollars == 2 && !self.known.last_pass();
            return self
                .known
                .place(place)
                .or(early.then_some(0))
                .map(Ir::Num)
                .ok_or_else(|| Problem::at(literal, format!("Unexpected: {}", &text[1..])));
        }
        let name = self.known.resolve(&self.profile.grammar.name(written));
        self.known.uses(&name);
        let place = match dollars {
            2 => Place::LabelPage(&name),
            3 => Place::LabelAddress(&name),
            _ => Place::LabelPhysicalPage(&name),
        };
        match self.known.place(place) {
            Some(value) => Ok(Ir::Num(value)),
            None if self.known.defined(&name) => {
                Err(Problem::at(literal, format!("Unexpected: {}", &text[1..])))
            }
            None if self.known.last_pass() => {
                Err(Problem::at(literal, format!("Label not found: {name}")))
            }
            // A label not defined yet is at 0, in no page.
            None if dollars == 3 => Ok(Ir::Num(0)),
            None => Ok(Ir::Num(-1)),
        }
    }

    /// `lhs op rhs`, for the binary expression `binary`.
    fn binary(&self, binary: &ast::BinExpr, lhs: Ir, rhs: Ir) -> Result<Ir, Problem> {
        let missing = || Problem::at(binary, "this expression is incomplete");
        let op = upper(binary.op()).ok_or_else(missing)?;
        let count = || bin(BinOp::And, rhs.clone(), Ir::Num(31));
        Ok(match op.as_str() {
            "+" => wrap(bin(BinOp::Add, lhs, rhs)),
            "-" => wrap(bin(BinOp::Sub, lhs, rhs)),
            "*" => wrap(bin(BinOp::Mul, lhs, rhs)),
            "/" => wrap(bin(BinOp::Div, lhs, rhs)),
            "%" | "MOD" => wrap(bin(BinOp::Mod, lhs, rhs)),
            "<<" | "SHL" => wrap(bin(BinOp::Shl, lhs, count())),
            // `lhs` is already sign-extended, so the IR's shift is
            // SjASMPlus's arithmetic one.
            ">>" | "SHR" => bin(BinOp::Shr, lhs, count()),
            ">>>" => wrap(bin(
                BinOp::Shr,
                bin(BinOp::And, lhs, Ir::Num(MASK)),
                count(),
            )),
            "&" | "AND" => bin(BinOp::And, lhs, rhs),
            "|" | "OR" => bin(BinOp::Or, lhs, rhs),
            "^" | "XOR" => bin(BinOp::Xor, lhs, rhs),
            "&&" => truth(bin(BinOp::And, nonzero(lhs), nonzero(rhs))),
            "||" => truth(bin(BinOp::Or, nonzero(lhs), nonzero(rhs))),
            "=" | "==" => truth(bin(BinOp::Eq, lhs, rhs)),
            "!=" => truth(bin(BinOp::Ne, lhs, rhs)),
            "<" => truth(bin(BinOp::Lt, lhs, rhs)),
            ">" => truth(bin(BinOp::Gt, lhs, rhs)),
            "<=" => truth(bin(BinOp::Le, lhs, rhs)),
            ">=" => truth(bin(BinOp::Ge, lhs, rhs)),
            "<?" => smaller(lhs, rhs),
            ">?" => larger(lhs, rhs),
            other => return Err(Problem::at(binary, format!("`{other}` is not lowered"))),
        })
    }

    /// `expr` with a `-` before it that binds as SjASMPlus's unary minus
    /// does, to its first term only: after `(ix-`, `3+1` is -3+1.
    fn negated(&self, expr: &ast::Expr) -> Result<Ir, Problem> {
        match expr {
            ast::Expr::Binary(binary) => {
                let missing = || Problem::at(binary, "this expression is incomplete");
                let lhs = self.negated(&binary.lhs().ok_or_else(missing)?)?;
                let rhs = self.expr(&binary.rhs().ok_or_else(missing)?)?;
                self.binary(binary, lhs, rhs)
            }
            _ => Ok(wrap(Ir::Neg(Box::new(self.expr(expr)?)))),
        }
    }

    fn literal(&self, literal: &ast::Literal) -> Result<Ir, Problem> {
        let token = literal
            .token()
            .ok_or_else(|| Problem::at(literal, "this expression is incomplete"))?;
        let rules = &self.profile.lexical;
        match token.kind() {
            // A binary number written with the operand prefix, `%101`, is two
            // tokens touching: the prefix and the digits.
            kinds::NUMBER | kinds::PERCENT => {
                let text = literal.syntax().text().to_string();
                let value = number_value(&text, rules).ok_or_else(|| {
                    Problem::at(literal, format!("`{text}` is not a valid number"))
                })?;
                // SjASMPlus reads up to 32 bits and keeps them signed:
                // `$FFFFFFFF` is -1, and `$100000000` is refused.
                let value = u32::try_from(value)
                    .map_err(|_| Problem::at(literal, format!("Overflow: {text}")))?;
                Ok(Ir::Num(i64::from(value.cast_signed())))
            }
            // A string is its bytes packed big-endian, keeping the last four:
            // `'ab'` is $6162.
            kinds::STRING => {
                let text = token.text();
                super::text::bytes(text)
                    .map(|bytes| Ir::Num(super::text::packed(&bytes)))
                    .ok_or_else(|| Problem::at(literal, format!("{text} is not a whole string")))
            }
            // `$`, or a word the profile reads as the address of the line's
            // start.
            kinds::DOLLAR | kinds::IDENT => Ok(Ir::Pc),
            _ => Err(Problem::at(
                literal,
                format!("`{}` starts no value lowering knows", token.text()),
            )),
        }
    }
}

/// The low 32 bits.
const MASK: i64 = 0xFFFF_FFFF;
/// The 32-bit sign bit.
const SIGN: i64 = 0x8000_0000;

/// `expr` kept to 32 bits and read as signed, as SjASMPlus's `int32_t`.
fn wrap(expr: Ir) -> Ir {
    bin(
        BinOp::Sub,
        bin(
            BinOp::And,
            bin(BinOp::Add, expr, Ir::Num(SIGN)),
            Ir::Num(MASK),
        ),
        Ir::Num(SIGN),
    )
}

/// Whether `expr` is not zero, as an IR truth value, 0 or 1. SjASMPlus
/// reads both sides of `&&` and `||`, so an error on the side that decides
/// nothing still refuses the line; the IR's `LogAnd` and `LogOr` would stop
/// early, so these combine two of these with `And` and `Or`.
fn nonzero(expr: Ir) -> Ir {
    bin(BinOp::Ne, expr, Ir::Num(0))
}

/// An IR truth value, 0 or 1, as SjASMPlus's: 0 or -1.
fn truth(expr: Ir) -> Ir {
    Ir::Neg(Box::new(expr))
}

/// `a <? b`, the smaller: `b + (a - b) * (a < b)`. Both are 32-bit, so the
/// difference fits the IR's 64 bits.
fn smaller(a: Ir, b: Ir) -> Ir {
    let less = bin(BinOp::Lt, a.clone(), b.clone());
    bin(
        BinOp::Add,
        b.clone(),
        bin(BinOp::Mul, bin(BinOp::Sub, a, b), less),
    )
}

/// `a >? b`, the larger: `b + (a - b) * (a > b)`.
fn larger(a: Ir, b: Ir) -> Ir {
    let more = bin(BinOp::Gt, a.clone(), b.clone());
    bin(
        BinOp::Add,
        b.clone(),
        bin(BinOp::Mul, bin(BinOp::Sub, a, b), more),
    )
}

/// The name a reference reads: the word, after any `?`, or a temporary
/// label reference's number and direction, as in `1_b`.
fn name_token(name: &ast::NameRef) -> Option<lang198x_syntax::SyntaxToken> {
    name.syntax()
        .children()
        .filter_map(|element| element.into_token())
        .find(|token| matches!(token.kind(), kinds::IDENT | kinds::NUMBER))
}

/// The second value of `PAIR(hi,lo)`.
pub(crate) fn pair_low(pair: &ast::UnaryExpr) -> Option<ast::Expr> {
    pair.syntax()
        .children()
        .filter_map(|element| element.into_node())
        .filter_map(ast::Expr::cast)
        .nth(1)
}

fn upper(token: Option<lang198x_syntax::SyntaxToken>) -> Option<String> {
    token.map(|t| t.text().to_ascii_uppercase())
}

fn bin(op: BinOp, lhs: Ir, rhs: Ir) -> Ir {
    Ir::Bin(op, Box::new(lhs), Box::new(rhs))
}

#[cfg(test)]
mod tests;

/// `ir` with each `/` or `%` whose right side `value` reads as 0 made 0,
/// as SjASMPlus's `ParseExpMul` makes it, and whether it held one.
pub(crate) fn zero_divisions(ir: &Ir, value: &dyn Fn(&Ir) -> Option<i64>) -> (Ir, bool) {
    fn walk(ir: &Ir, value: &dyn Fn(&Ir) -> Option<i64>, divided: &mut bool) -> Ir {
        let mut inner = |inner: &Ir| Box::new(walk(inner, value, divided));
        match ir {
            Ir::Bin(op @ (BinOp::Div | BinOp::Mod), lhs, rhs) => {
                let rhs = inner(rhs);
                if value(&rhs) == Some(0) {
                    *divided = true;
                    return Ir::Num(0);
                }
                Ir::Bin(*op, inner(lhs), rhs)
            }
            Ir::Bin(op, lhs, rhs) => {
                let lhs = inner(lhs);
                Ir::Bin(*op, lhs, inner(rhs))
            }
            Ir::Lo(x) => Ir::Lo(inner(x)),
            Ir::Hi(x) => Ir::Hi(inner(x)),
            Ir::Bank(x) => Ir::Bank(inner(x)),
            Ir::Neg(x) => Ir::Neg(inner(x)),
            Ir::BitNot(x) => Ir::BitNot(inner(x)),
            Ir::LogNot(x) => Ir::LogNot(inner(x)),
            other => other.clone(),
        }
    }
    let mut divided = false;
    let ir = walk(ir, value, &mut divided);
    (ir, divided)
}
