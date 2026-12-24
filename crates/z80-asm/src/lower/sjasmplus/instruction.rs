//! Instructions, with what SjASMPlus 1.24.0 adds to the Z80's own.
//!
//! SjASMPlus repeats an instruction for each further operand: `sub b,c` is
//! `sub b : sub c`, `push af,bc` is two pushes, and `call z,1,2` is
//! `call z,1 : call 2`. It expands fake instructions into real ones, such as
//! `ld bc,de` into `ld b,d : ld c,e`, and `ldi a,(hl)` into
//! `ld a,(hl) : inc hl`. It also takes a lone operand to `add`, `adc` or `sbc`
//! as `a,operand`, spells `sll` as `sli` too, reads `ex af` as `ex af,af'`,
//! and spells the index registers' halves `xh`, `hx` and `ixh` alike. Each
//! rule was measured on SjASMPlus 1.24.0; `measured-instructions.tsv` holds
//! the lines.
//!
//! Each real instruction is lowered by the shared instruction lowering,
//! from its text read again under SjASMPlus's profile. A line that needs
//! none of this is lowered as written, so its problems keep their place.

use asm198x_ir::{Expr as Ir, Operation, Piece};

use super::super::Cpu;
use super::super::Warning;
use super::super::expr::{Known, Problem};
use super::super::instruction::{self as shared, Lowered};
use super::warnings::truncated;
use crate::ast::{self, SourceFile, Statement, View};
use crate::expand::sjasmplus::Syntax;
use crate::profile::Profile;

/// Lowers `instruction` to the real instructions SjASMPlus assembles for it,
/// in order, with the warnings SjASMPlus gives as it reads them.
pub(crate) fn lower(
    instruction: &ast::Instruction,
    profile: &Profile,
    cpu: Cpu,
    known: &dyn Known,
    syntax: Syntax,
) -> Result<(Vec<Lowered>, Vec<Warning>), Problem> {
    let mnemonic = instruction
        .mnemonic()
        .map(|t| super::bare(t.text()).to_ascii_lowercase())
        .ok_or_else(|| Problem::at(instruction, "expected a mnemonic"))?;
    let written: Vec<String> = instruction
        .operands()
        .map(|operand| operand.syntax().text().to_string().trim().to_owned())
        .collect();
    let lowering = Lowering {
        instruction,
        profile,
        cpu,
        known,
        syntax,
    };
    let mut operands = written
        .iter()
        .map(|operand| lowering.as_read(&mnemonic, &names_apart(operand, syntax.any_case)))
        .collect::<Result<Vec<_>, _>>()?;
    bracket_ports(&mnemonic, &mut operands);
    if matches!(mnemonic.as_str(), "in" | "out") && operands.iter().any(|o| o.starts_with('[')) {
        return Err(Problem::at(
            instruction,
            "SjASMPlus takes no square brackets around a port",
        ));
    }
    let mut warned = Vec::new();
    if let Some(lowered) = lowering.own(&mnemonic, &operands, cpu, &mut warned)? {
        return Ok((vec![lowered], warned));
    }
    let mut real = Vec::new();
    let mut split = if syntax.double_comma {
        double_comma_groups(&mnemonic, &operands)
    } else {
        groups(&mnemonic, &operands)
    }
    .map_err(|refused| Problem::at(instruction, refused))?;
    if mnemonic == "pop" && syntax.reverse_pop {
        split.reverse();
    }
    for (group_mnemonic, mut group) in split {
        lowering.byte_first(&group_mnemonic, &mut group, &mut warned);
        warned.extend(lowering.low_memory(&group_mnemonic, &group));
        if let Some(built) = lowering.out_zero(&group_mnemonic, &group, &mut warned)? {
            real.push(Step::Built(built));
            continue;
        }
        if let Some(built) = lowering.copied(&group_mnemonic, &group)? {
            real.push(Step::Built(built));
            continue;
        }
        let (steps, fake) = lowering.expand(&group_mnemonic, &group)?;
        if fake {
            // `Options::noFakes`: refused, or warned of, with the line from
            // the instruction on.
            let line = instruction.syntax().text().trim().to_owned();
            if syntax.no_fakes {
                return Err(Problem::at(
                    instruction,
                    format!("Fake instructions are not enabled: {line}"),
                ));
            }
            if syntax.fake_warning {
                warned.push(Warning::Fake(line));
            }
        }
        real.extend(steps.into_iter().map(Step::Text));
    }
    let unchanged = matches!(real.as_slice(),
        [Step::Text((m, ops))] if *m == mnemonic && *ops == written);
    if unchanged {
        let lowered = lowering.checked(
            &mnemonic,
            &written,
            shared::lower(instruction, profile, cpu, known)?,
        )?;
        return Ok((vec![lowered], warned));
    }
    let lowered = real
        .into_iter()
        .map(|step| match step {
            Step::Text((m, ops)) => lowering.real(&m, &ops),
            Step::Built(lowered) => Ok(lowered),
        })
        .collect::<Result<_, _>>()?;
    Ok((lowered, warned))
}

/// The refusal where the syntax option `b` makes a value memory.
const NO_MEMORY: &str = "Illegal instruction (can't access memory)";

/// One real instruction: as text for the shared lowering, or already built.
enum Step {
    Text(Text),
    Built(Lowered),
}

/// An instruction as text: its mnemonic and operands.
type Text = (String, Vec<String>);

struct Lowering<'a> {
    instruction: &'a ast::Instruction,
    profile: &'a Profile,
    cpu: Cpu,
    known: &'a dyn Known,
    syntax: Syntax,
}

impl Lowering<'_> {
    /// `operand` as SjASMPlus reads it under the syntax options: with `M`,
    /// `m` is `(hl)`; with `B`, parentheses only group, so `(5)` is 5 and
    /// `(hl)` is the name `hl`, which is no label. `(c)` in `in` and `out`
    /// stays the port.
    fn as_read(&self, mnemonic: &str, operand: &str) -> Result<String, Problem> {
        if self.syntax.m_memory && operand.eq_ignore_ascii_case("m") {
            return Ok("(hl)".to_owned());
        }
        if self.syntax.brackets == 2
            && !(matches!(mnemonic, "in" | "out") && operand.eq_ignore_ascii_case("(c)"))
            && operand.starts_with('(')
            && let Some(inner) = enclosed(operand)
        {
            let inner = inner.trim();
            let word: String = inner
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '\'')
                .collect();
            if kind(&word) != Kind::Other || register_code(&word).is_some() {
                return Err(Problem::at(
                    self.instruction,
                    format!("Label not found: {word}"),
                ));
            }
            return Ok(inner.to_owned());
        }
        // The shared lowering reads PasmoNext's rules for these, where a
        // parenthesis opens memory. SjASMPlus reads a value, so
        // `jp (5)+1` and `add hl,(5)` are written to start another way.
        if !matches!(kind(operand), Kind::Other) {
            return Ok(operand.to_owned());
        }
        let grouped = operand.starts_with('(');
        let whole = enclosed(operand).is_some();
        match mnemonic {
            "jp" if grouped && !whole => return Ok(format!("0+{operand}")),
            "add" | "nextreg" if grouped && self.syntax.brackets == 0 => {
                return Ok(format!("0+{operand}"));
            }
            "add" if grouped && !whole => return Ok(format!("0+{operand}")),
            _ => {}
        }
        Ok(operand.to_owned())
    }

    /// The R800's multiplies, which SjASMPlus takes on any target: `mulub`
    /// of `a` by `b`, `c`, `d` or `e`, and `muluw` of `hl` by `bc` or `sp`.
    /// The first operand may be left out, and they don't repeat.
    fn r800(&self, mnemonic: &str, operands: &[String]) -> Result<Lowered, Problem> {
        let operands: Vec<String> = operands.iter().map(|o| o.to_ascii_lowercase()).collect();
        let first = if mnemonic == "mulub" { "a" } else { "hl" };
        let by = match operands.as_slice() {
            [start, rest @ ..] if start == first => rest,
            all => all,
        };
        let opcode = match (mnemonic, by.first().map(String::as_str)) {
            ("mulub", Some("b")) => 0xC1,
            ("mulub", Some("c")) => 0xC9,
            ("mulub", Some("d")) => 0xD1,
            ("mulub", Some("e")) => 0xD9,
            ("muluw", Some("bc")) => 0xC3,
            ("muluw", Some("sp")) => 0xF3,
            _ => {
                let line = self.instruction.syntax().text();
                let message = format!("Illegal instruction: {}", line.trim());
                return Err(Problem::at(self.instruction, message));
            }
        };
        if by.len() > 1 {
            let message = format!("Unexpected: ,{}", by[1..].join(","));
            return Err(Problem::at(self.instruction, message));
        }
        Ok(Lowered {
            op: Operation::ComputedInstruction(vec![Piece::Lit(0xED), Piece::Lit(opcode)]),
            quirks: Vec::new(),
        })
    }

    /// `setbrk type,start,end` or `clrbrk` with the same: the opcode, a byte
    /// and two words.
    fn watched(
        &self,
        mnemonic: &str,
        opcode: &[u8],
        operands: &[String],
        warned: &mut Vec<Warning>,
    ) -> Result<Lowered, Problem> {
        let [kind, start, end] = operands else {
            let word = mnemonic.to_ascii_uppercase();
            let message = if operands.len() < 3 {
                format!("[{word}] syntax: {word} <type>, <start_address>, <end_address>")
            } else {
                format!("Unexpected: ,{}", operands[3..].join(","))
            };
            return Err(Problem::at(self.instruction, message));
        };
        let mut bytes = opcode.to_vec();
        for (operand, bits) in [(kind, 8), (start, 16), (end, 16)] {
            let value = self
                .value(operand)?
                .eval_with(&|name| self.known.value(name), self.known.pc(), 0)
                .map_err(|error| Problem::at(self.instruction, error.message))?;
            warned.extend(truncated(value, bits));
            bytes.extend_from_slice(&value.to_le_bytes()[..bits as usize / 8]);
        }
        Ok(Lowered {
            op: Operation::ComputedInstruction(bytes.into_iter().map(Piece::Lit).collect()),
            quirks: Vec::new(),
        })
    }

    /// `lowered` without its quirks, or refused where the syntax option `b`
    /// lets parentheses mean only memory and they were read as a value:
    /// `ld b,(5)`. As in `ParseExpressionMemAccess`, they mean memory only
    /// around the whole operand, so `ld b,(5)+1` is a value. `call`, `jr`
    /// and `djnz` take their address in parentheses under either.
    fn checked(
        &self,
        mnemonic: &str,
        operands: &[String],
        lowered: Lowered,
    ) -> Result<Lowered, Problem> {
        // The shared lowering makes no note of a bit number in parentheses.
        let grouped = matches!(mnemonic, "bit" | "res" | "set")
            || lowered
                .quirks
                .contains(&super::super::Quirk::ParenthesisedValue);
        if self.syntax.brackets == 1
            && grouped
            && !matches!(mnemonic, "call" | "jr" | "djnz")
            && operands
                .iter()
                .any(|o| enclosed(o).is_some() && matches!(kind(o), Kind::Other))
        {
            return Err(Problem::at(self.instruction, NO_MEMORY));
        }
        Ok(quiet(lowered))
    }

    /// The real instructions one group stands for, and whether SjASMPlus
    /// counts them a fake instruction.
    fn expand(&self, mnemonic: &str, operands: &[String]) -> Result<(Vec<Text>, bool), Problem> {
        let mut ops: Vec<String> = operands.iter().map(|o| half(o)).collect();
        // `ns` and `s` are other names for `p` and `m`.
        if let ("jp" | "call", [condition, _]) | ("ret", [condition]) =
            (mnemonic, ops.as_mut_slice())
        {
            match condition.to_ascii_lowercase().as_str() {
                "ns" => "p".clone_into(condition),
                "s" => "m".clone_into(condition),
                _ => {}
            }
        }
        let kinds: Vec<Kind> = ops.iter().map(|o| kind(o)).collect();
        let one = |m: &str, ops: &[&str]| -> Text {
            (m.to_owned(), ops.iter().map(|o| (*o).to_owned()).collect())
        };
        let mnemonic = if mnemonic == "sli" { "sll" } else { mnemonic };
        let steps = match (mnemonic, kinds.as_slice()) {
            ("ex", [Kind::Pair(p)]) if p == "af" => vec![one("ex", &["af", "af'"])],
            ("ex", [Kind::Pair(a), Kind::Pair(b)]) if a == "af" && b == "af" => {
                vec![one("ex", &["af", "af'"])]
            }
            // `jp (5)` jumps to 5: only `(hl)`, `(ix)` and `(iy)` jump
            // through a register.
            ("jp", [.., Kind::Other]) if ops.last().is_some_and(|o| o.starts_with('(')) => {
                let mut ops = ops.clone();
                if let Some(last) = ops.last_mut()
                    && let Some(inner) = enclosed(last)
                {
                    *last = inner.trim().to_owned();
                }
                vec![(mnemonic.to_owned(), ops)]
            }
            // `mirror a` is the only form, and a bare `mirror` is it.
            ("mirror", []) => vec![one("mirror", &["a"])],
            ("mirror", [Kind::Pair(_)]) => {
                return Err(Problem::at(
                    self.instruction,
                    "[MIRROR] Illegal operand (can be only register A)",
                ));
            }
            ("add" | "adc" | "sbc", [kind]) if !matches!(kind, Kind::Pair(_)) => {
                vec![one(mnemonic, &["a", &ops[0]])]
            }
            // `sla hl` is `add hl,hl`, one byte where two shifts take four.
            ("sla", [Kind::Pair(p)]) if p == "hl" => vec![one("add", &["hl", "hl"])],
            ("rl" | "rr" | "sla" | "sll" | "sra" | "srl", [Kind::Pair(p)]) if is_main(p) => {
                let (hi, lo) = halves(p);
                match mnemonic {
                    "rl" => vec![one("rl", &[lo]), one("rl", &[hi])],
                    "rr" => vec![one("rr", &[hi]), one("rr", &[lo])],
                    "sra" | "srl" => vec![one(mnemonic, &[hi]), one("rr", &[lo])],
                    _ => vec![one(mnemonic, &[lo]), one("rl", &[hi])],
                }
            }
            ("add" | "adc" | "sbc", [Kind::Pair(d), Kind::Pair(s)]) if d == "de" && is_wide(s) => {
                vec![
                    one("ex", &["de", "hl"]),
                    one(mnemonic, &["hl", swapped(s)]),
                    one("ex", &["de", "hl"]),
                ]
            }
            ("sub", [Kind::Pair(d), Kind::Pair(s)]) if d == "hl" && is_wide(s) => {
                vec![one("or", &["a"]), one("sbc", &["hl", s])]
            }
            ("sub", [Kind::Pair(d), Kind::Pair(s)]) if d == "de" && is_wide(s) => vec![
                one("or", &["a"]),
                one("ex", &["de", "hl"]),
                one("sbc", &["hl", swapped(s)]),
                one("ex", &["de", "hl"]),
            ],
            ("ld", [dest, src]) => self
                .ld(dest, src)
                .unwrap_or_else(|| vec![one("ld", &[&ops[0], &ops[1]])]),
            ("ldi" | "ldd", []) => vec![one(mnemonic, &[])],
            ("ldi" | "ldd", [_]) if plain_step(mnemonic, &ops[0]) => vec![one(mnemonic, &[])],
            ("ldi" | "ldd", [dest, src]) => {
                let step = if mnemonic == "ldi" { "inc" } else { "dec" };
                step_fake(mnemonic, step, dest, src, &ops).ok_or_else(|| {
                    Problem::at(
                        self.instruction,
                        format!("`{mnemonic}` has no form for these operands"),
                    )
                })?
            }
            _ => vec![(mnemonic.to_owned(), ops.clone())],
        };
        // The forms SjASMPlus builds under `Options::noFakes`.
        let fake = match (mnemonic, kinds.as_slice()) {
            ("rl" | "rr" | "sla" | "sll" | "sra" | "srl", [Kind::Pair(p)]) => {
                is_main(p) || (mnemonic == "sla" && p == "hl")
            }
            ("add" | "adc" | "sbc", [Kind::Pair(d), Kind::Pair(s)]) => d == "de" && is_wide(s),
            ("sub", [Kind::Pair(d), Kind::Pair(s)]) => (d == "hl" || d == "de") && is_wide(s),
            ("ld", [dest, src]) => self.ld(dest, src).is_some(),
            ("ldi" | "ldd", [_, _]) => true,
            _ => false,
        };
        Ok((steps, fake))
    }

    /// `ld` between register pairs, or a pair and memory, which SjASMPlus
    /// builds from byte loads, or `push` and `pop` where a byte load cannot
    /// reach: `ld hl,ix` is `push ix : pop hl`.
    fn ld(&self, dest: &Kind, src: &Kind) -> Option<Vec<Text>> {
        let one =
            |m: &str, ops: [&str; 2]| -> Text { (m.to_owned(), ops.map(str::to_owned).to_vec()) };
        let single = |m: &str, op: &str| -> Text { (m.to_owned(), vec![op.to_owned()]) };
        match (dest, src) {
            (Kind::Pair(d), Kind::Pair(s)) if is_loadable(d) && is_loadable(s) => {
                let index = |p: &str| matches!(p, "ix" | "iy");
                if (d == "hl" && index(s)) || (index(d) && (s == "hl" || (index(s) && d != s))) {
                    return Some(vec![single("push", s), single("pop", d)]);
                }
                let ((dh, dl), (sh, sl)) = (halves(d), halves(s));
                Some(vec![one("ld", [dh, sh]), one("ld", [dl, sl])])
            }
            (Kind::Pair(d), Kind::Memory(m)) if is_main(d) => {
                let (hi, lo) = halves(d);
                match m {
                    Memory::Indexed { reg, disp } => Some(vec![
                        one("ld", [lo, &indexed(reg, disp, 0)]),
                        one("ld", [hi, &indexed(reg, disp, 1)]),
                    ]),
                    Memory::Reg(r) if r == "hl" && d != "hl" => Some(vec![
                        one("ld", [lo, "(hl)"]),
                        single("inc", "hl"),
                        one("ld", [hi, "(hl)"]),
                        single("dec", "hl"),
                    ]),
                    _ => None,
                }
            }
            (Kind::Memory(m), Kind::Pair(s)) if is_main(s) => {
                let (hi, lo) = halves(s);
                match m {
                    Memory::Indexed { reg, disp } => Some(vec![
                        one("ld", [&indexed(reg, disp, 0), lo]),
                        one("ld", [&indexed(reg, disp, 1), hi]),
                    ]),
                    Memory::Reg(r) if r == "hl" && s != "hl" => Some(vec![
                        one("ld", ["(hl)", lo]),
                        single("inc", "hl"),
                        one("ld", ["(hl)", hi]),
                        single("dec", "hl"),
                    ]),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// `out (c),n`, which SjASMPlus takes only where `n` is a byte that comes
    /// to 0, the undocumented `ED 71`, warning that it is unstable. Any
    /// other value is an illegal instruction. The value is needed as the
    /// line is read; one not known yet is 0 before the last pass.
    fn out_zero(
        &self,
        mnemonic: &str,
        operands: &[String],
        warned: &mut Vec<Warning>,
    ) -> Result<Option<Lowered>, Problem> {
        let [port, value] = operands else {
            return Ok(None);
        };
        if mnemonic != "out"
            || kind(port) != Kind::Memory(Memory::Reg("c".to_owned()))
            || kind(value) != Kind::Other
            || register_code(value).is_some()
        {
            return Ok(None);
        }
        let value = self
            .value(value)?
            .eval_with(&|name| self.known.value(name), self.known.pc(), 0)
            .map_err(|error| Problem::at(self.instruction, error.message))?;
        warned.extend(truncated(value, 8));
        if value & 0xFF != 0 {
            return Err(Problem::at(self.instruction, "Illegal instruction"));
        }
        warned.push(Warning::Out0);
        Ok(Some(Lowered {
            op: Operation::ComputedInstruction(vec![Piece::Lit(0xED), Piece::Lit(0x71)]),
            quirks: Vec::new(),
        }))
    }

    /// The mnemonics that are SjASMPlus's own: `exa`, `exd` and `inf`, short
    /// for `ex af,af'`, `ex de,hl` and `in f,(c)`; the Next's `mul`, whose
    /// operands SjASMPlus reads and drops; and the CSpect emulator's `break`,
    /// `exit`, `setbrk` and `clrbrk`, which only `--zxnext=cspect` turns on.
    /// `None` for any other instruction.
    fn own(
        &self,
        mnemonic: &str,
        operands: &[String],
        cpu: Cpu,
        warned: &mut Vec<Warning>,
    ) -> Result<Option<Lowered>, Problem> {
        let refused = |message: String| Err(Problem::at(self.instruction, message));
        let bytes: &[u8] = match mnemonic {
            "exa" => &[0x08],
            "exd" => &[0xEB],
            "inf" => &[0xED, 0x70],
            // `in f,(c)` or `in (c)`, which only sets the flags.
            "in" if matches!(operands, [port] | [_, port] if port.eq_ignore_ascii_case("(c)"))
                && (operands.len() == 1 || operands[0].eq_ignore_ascii_case("f")) =>
            {
                return Ok(Some(Lowered {
                    op: Operation::ComputedInstruction(vec![Piece::Lit(0xED), Piece::Lit(0x70)]),
                    quirks: Vec::new(),
                }));
            }
            "mulub" | "muluw" => return self.r800(mnemonic, operands).map(Some),
            "mul" | "break" | "exit" | "setbrk" | "clrbrk" if cpu != Cpu::Z80N => return Ok(None),
            "mul" => {
                let operands: Vec<String> =
                    operands.iter().map(|o| o.to_ascii_lowercase()).collect();
                let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
                return match operands.as_slice() {
                    [] | ["de"] | ["d", "e"] => self.real("mul", &[]).map(Some),
                    _ => refused("Z80N MUL exist only with \"D,E\" arguments".to_owned()),
                };
            }
            "break" => &[0xFD, 0x00],
            "exit" => &[0xDD, 0x00],
            "setbrk" => &[0xED, 0x01],
            "clrbrk" => &[0xED, 0x02],
            _ => return Ok(None),
        };
        if matches!(mnemonic, "break" | "exit" | "setbrk" | "clrbrk") && !self.syntax.cspect {
            return refused(format!(
                "[{}] fake instruction \"{mnemonic}\" must be specifically enabled by \
                 --zxnext=cspect option",
                mnemonic.to_ascii_uppercase()
            ));
        }
        if matches!(mnemonic, "setbrk" | "clrbrk") {
            return self.watched(mnemonic, bytes, operands, warned).map(Some);
        }
        if !operands.is_empty() {
            return refused(format!("Unexpected: {}", operands.join(",")));
        }
        Ok(Some(Lowered {
            op: Operation::ComputedInstruction(bytes.iter().copied().map(Piece::Lit).collect()),
            quirks: Vec::new(),
        }))
    }

    /// The undocumented indexed forms that also copy the result into a
    /// register, which the shared lowering has no form for: `set 1,(ix+1),b`
    /// and `rl (ix+1),c` are `DD CB d op` with the register in the low bits.
    fn copied(&self, mnemonic: &str, operands: &[String]) -> Result<Option<Lowered>, Problem> {
        let mnemonic = if mnemonic == "sli" { "sll" } else { mnemonic };
        let base = |m: &str| -> Option<u8> {
            Some(match m {
                "rlc" => 0x00,
                "rrc" => 0x08,
                "rl" => 0x10,
                "rr" => 0x18,
                "sla" => 0x20,
                "sra" => 0x28,
                "sll" => 0x30,
                "srl" => 0x38,
                "res" => 0x80,
                "set" => 0xC0,
                _ => return None,
            })
        };
        let Some(op) = base(mnemonic) else {
            return Ok(None);
        };
        let (bit, place, target) = match operands {
            [bit, place, target] if op >= 0x80 => (Some(bit), place, target),
            [place, target] if op < 0x80 => (None, place, target),
            _ => return Ok(None),
        };
        let (Kind::Memory(Memory::Indexed { reg, disp }), Some(code)) =
            (kind(place), register_code(target))
        else {
            return Ok(None);
        };
        if self.syntax.brackets == 1 && bit.is_some_and(|bit| enclosed(bit).is_some()) {
            return Err(Problem::at(self.instruction, NO_MEMORY));
        }
        let last = match bit {
            Some(bit) => Piece::Packed {
                expr: Ir::Bin(
                    asm198x_ir::BinOp::Mul,
                    Box::new(self.value(bit)?),
                    Box::new(Ir::Num(8)),
                ),
                bytes: 1,
                scale: 1,
                min: 0,
                max: 56,
                mask: 0x38,
                or_bits: u32::from(op | code),
                what: "bit number",
            },
            None => Piece::Lit(op | code),
        };
        Ok(Some(Lowered {
            op: Operation::ComputedInstruction(vec![
                Piece::Lit(if reg == "ix" { 0xDD } else { 0xFD }),
                Piece::Lit(0xCB),
                Piece::Val {
                    expr: self.displacement(&disp)?,
                    bytes: 1,
                    rel: false,
                    signed: true,
                },
                last,
            ]),
            quirks: Vec::new(),
        }))
    }

    /// SjASMPlus reads a bit number, an `rst` address and an `im` mode as
    /// a byte, cut to 8 bits with `check8`'s warning, and checks it only
    /// then: `bit 256,e` is `bit 0,e`. A value not known yet is left to the
    /// shared lowering.
    fn byte_first(&self, mnemonic: &str, operands: &mut [String], warned: &mut Vec<Warning>) {
        if !matches!(mnemonic, "bit" | "res" | "set" | "rst" | "im") {
            return;
        }
        let Some(first) = operands.first_mut() else {
            return;
        };
        let Some(value) = self.value(first).ok().and_then(|ir| {
            ir.eval_with(&|name| self.known.value(name), self.known.pc(), 0)
                .ok()
        }) else {
            return;
        };
        if (0..=0xFF).contains(&value) {
            return;
        }
        warned.extend(truncated(value, 8));
        *first = (value & 0xFF).to_string();
    }

    /// The warning `checkLowMemory` gives for an `ld` that reads an address
    /// written in parentheses and below 256: `ld a,(5)`. Square brackets
    /// give none, and neither does a store.
    fn low_memory(&self, mnemonic: &str, operands: &[String]) -> Option<Warning> {
        let ("ld", [to, from]) = (mnemonic, operands) else {
            return None;
        };
        let loads = match kind(to) {
            Kind::Byte => to.eq_ignore_ascii_case("a"),
            Kind::Pair(pair) => pair != "af",
            _ => false,
        };
        if !loads || !from.starts_with('(') || kind(from) != Kind::Other {
            return None;
        }
        let address = self
            .value(enclosed(from)?)
            .ok()?
            .eval_with(&|name| self.known.value(name), self.known.pc(), 0)
            .ok()?;
        let [low, high, ..] = address.to_le_bytes();
        (high == 0).then_some(Warning::LowMemory(low))
    }

    /// The value of the expression `text`, with SjASMPlus's meaning.
    fn value(&self, text: &str) -> Result<Ir, Problem> {
        self.read(text, false)
    }

    /// An index displacement as written after the register: `+5`, `-3`, or
    /// nothing.
    fn displacement(&self, disp: &str) -> Result<Ir, Problem> {
        match disp.chars().next() {
            None => Ok(Ir::Num(0)),
            Some('+') => self.read(&disp[1..], false),
            Some(_) => self.read(&disp[1..], true),
        }
    }

    fn read(&self, text: &str, negated: bool) -> Result<Ir, Problem> {
        let source = format!(" dd {text}\n");
        let parse = crate::parse(&source, *self.profile)
            .map_err(|error| Problem::at(self.instruction, format!("{error:?}")))?;
        let expr = SourceFile::cast(parse.tree().root())
            .and_then(|file| file.lines().next())
            .and_then(|line| line.statement())
            .and_then(|statement| match statement {
                Statement::Directive(directive) => directive.operands().next(),
                _ => None,
            })
            .and_then(|operand| operand.expr())
            .ok_or_else(|| Problem::at(self.instruction, format!("`{text}` is not a value")))?;
        let lowered = if negated {
            super::expr::lower_negated(&expr, self.profile, self.known)
        } else {
            super::expr::lower(&expr, self.profile, self.known)
        };
        lowered.map_err(|problem| Problem::at(self.instruction, problem.message))
    }

    /// One real instruction, read again under the profile and lowered by the
    /// shared lowering, with any problem placed on the original line.
    fn real(&self, mnemonic: &str, operands: &[String]) -> Result<Lowered, Problem> {
        let text = format!(" {mnemonic} {}\n", operands.join(","));
        let elsewhere = |problem: Problem| Problem {
            range: self.instruction.syntax().text_range(),
            ..problem
        };
        let parse = crate::parse(&text, *self.profile)
            .map_err(|error| Problem::at(self.instruction, format!("{error:?}")))?;
        if let Some(diagnostic) = parse.diagnostics().first() {
            return Err(Problem::at(
                self.instruction,
                diagnostic.message().to_owned(),
            ));
        }
        let instruction = SourceFile::cast(parse.tree().root())
            .and_then(|file| file.lines().next())
            .and_then(|line| line.statement())
            .and_then(|statement| match statement {
                Statement::Instruction(instruction) => Some(instruction),
                _ => None,
            })
            .ok_or_else(|| {
                Problem::at(
                    self.instruction,
                    format!("`{mnemonic}` is not an instruction here"),
                )
            })?;
        shared::lower(&instruction, self.profile, self.cpu, self.known)
            .map_err(elsewhere)
            .and_then(|lowered| self.checked(mnemonic, operands, lowered))
    }
}

/// `operand` with a name that only looks like a register or a condition kept
/// from being read as one. SjASMPlus takes those all in capitals or all in
/// small letters, so `Hl` is a label: `ld a,(Hl)` becomes `ld a,(0+Hl)`.
/// With `any_case`, which `OPT --syntax=i` sets, `Hl` is the register, but
/// `Nz` is still no condition.
fn names_apart(operand: &str, any_case: bool) -> String {
    let start = operand
        .find(|c: char| !matches!(c, '(' | '[') && !c.is_whitespace())
        .unwrap_or(operand.len());
    let (open, rest) = operand.split_at(start);
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '.' | '\'' | '?' | '!'))
        .unwrap_or(rest.len());
    let word = &rest[..end];
    let mixed = word.contains(|c: char| c.is_ascii_uppercase())
        && word.contains(|c: char| c.is_ascii_lowercase());
    let lower = word.to_ascii_lowercase();
    if mixed && any_case && is_reserved(&lower) && !is_condition(&lower) {
        format!("{open}{lower}{}", &rest[end..])
    } else if mixed && is_reserved(&lower) {
        format!("{open}0+{rest}")
    } else {
        operand.to_owned()
    }
}

/// Whether `word`, in small letters, is a register or condition of two
/// letters or more.
fn is_reserved(word: &str) -> bool {
    matches!(
        word,
        "af" | "af'"
            | "bc"
            | "de"
            | "hl"
            | "sp"
            | "ix"
            | "iy"
            | "ixh"
            | "ixl"
            | "iyh"
            | "iyl"
            | "xh"
            | "hx"
            | "xl"
            | "lx"
            | "yh"
            | "hy"
            | "yl"
            | "ly"
            | "nz"
            | "nc"
            | "po"
            | "pe"
            | "ns"
    )
}

/// `lowered` without PasmoNext's quirks, whose warnings are PasmoNext's.
fn quiet(lowered: Lowered) -> Lowered {
    Lowered {
        quirks: Vec::new(),
        ..lowered
    }
}

/// SjASMPlus's refusal of a copy into anything but a register.
const ILLEGAL_DESTINATION: &str = "Illegal destination register";

/// How SjASMPlus splits operands into instructions under `OPT
/// --syntax=a`: at each `,,`, which the parser keeps as an empty operand.
/// A comma then only separates one instruction's operands, so `and a,b`
/// is `and b`, as `CommonAluOpcode` reads it when the separator is not a
/// comma.
fn double_comma_groups(mnemonic: &str, operands: &[String]) -> Result<Vec<Text>, &'static str> {
    operands
        .split(String::is_empty)
        .map(|ops| {
            if ops.is_empty() && !operands.is_empty() {
                return Err("Operand expected");
            }
            let alu = matches!(mnemonic, "and" | "or" | "xor" | "cp")
                || (mnemonic == "sub"
                    && !ops
                        .first()
                        .is_some_and(|o| matches!(kind(o), Kind::Pair(_))));
            let ops = match ops {
                [a, value] if alu && a.eq_ignore_ascii_case("a") => std::slice::from_ref(value),
                _ => ops,
            };
            Ok((mnemonic.to_owned(), ops.to_vec()))
        })
        .collect()
}

/// Puts parentheses around a port written without them all round, beside
/// `a`: `in a,5` and `out (5)+1,a` are `in a,(5)` and `out ((5)+1),a`.
fn bracket_ports(mnemonic: &str, operands: &mut [String]) {
    let (register, port) = match mnemonic {
        "in" => (0, 1),
        "out" => (1, 0),
        _ => return,
    };
    for pair in operands.as_chunks_mut::<2>().0 {
        if pair[register].eq_ignore_ascii_case("a")
            && matches!(kind(&pair[port]), Kind::Other)
            && enclosed(&pair[port]).is_none()
        {
            pair[port] = format!("({})", pair[port]);
        }
    }
}

/// How SjASMPlus splits an instruction's operands into instructions, or
/// why it refuses them.
fn groups(mnemonic: &str, operands: &[String]) -> Result<Vec<Text>, &'static str> {
    let group = |ops: &[String]| (mnemonic.to_owned(), ops.to_vec());
    let alone = || operands.chunks(1).map(group).collect::<Vec<_>>();
    if operands.len() < 2 {
        return Ok(vec![group(operands)]);
    }
    let first = operands[0].to_ascii_lowercase();
    Ok(match mnemonic {
        "and" | "or" | "xor" | "cp" | "inc" | "dec" | "push" | "pop" | "rst" | "djnz" => alone(),
        // The undocumented `rl (ix+1),c` keeps its register.
        // After an indexed operand, a comma means a register to copy the
        // result into, and nothing else.
        "rl" | "rr" | "rlc" | "rrc" | "sla" | "sra" | "sll" | "sli" | "srl" => {
            let mut out = Vec::new();
            let mut at = 0;
            while at < operands.len() {
                let copy = at + 1 < operands.len()
                    && matches!(kind(&operands[at]), Kind::Memory(Memory::Indexed { .. }));
                if copy && register_code(&operands[at + 1]).is_none() {
                    return Err(ILLEGAL_DESTINATION);
                }
                let take = if copy { 2 } else { 1 };
                out.push(group(&operands[at..at + take]));
                at += take;
            }
            out
        }
        "sub" if !matches!(kind(&first), Kind::Pair(_)) => alone(),
        // Each instruction takes two operands when the first is `a` or a
        // register pair, and one otherwise, which is `a,operand`.
        "add" | "adc" | "sbc" => {
            let mut out = Vec::new();
            let mut at = 0;
            while at < operands.len() {
                let leads = operands[at].eq_ignore_ascii_case("a")
                    || matches!(kind(&operands[at]), Kind::Pair(_));
                let take = if leads && at + 1 < operands.len() {
                    2
                } else {
                    1
                };
                out.push(group(&operands[at..at + take]));
                at += take;
            }
            out
        }
        // A register with no fake is read alone; anything else takes two.
        "ldi" | "ldd" => {
            let mut out = Vec::new();
            let mut at = 0;
            while at < operands.len() {
                let take = if plain_step(mnemonic, &operands[at]) {
                    1
                } else {
                    2.min(operands.len() - at)
                };
                out.push(group(&operands[at..at + take]));
                at += take;
            }
            out
        }
        "jp" | "jr" | "call" => {
            let mut out = Vec::new();
            let mut at = 0;
            while at < operands.len() {
                let lead = is_condition(&operands[at].to_ascii_lowercase());
                let take = (if lead { 2 } else { 1 }).min(operands.len() - at);
                out.push(group(&operands[at..at + take]));
                at += take;
            }
            out
        }
        // `ld b,4,c,6` is two loads. A lone last operand is refused.
        "ld" | "in" | "out" | "nextreg" => operands.chunks(2).map(group).collect(),
        "bit" | "set" | "res" => {
            let mut out = Vec::new();
            let mut at = 0;
            while at < operands.len() {
                // The undocumented `set 1,(ix+1),b` takes a third operand,
                // which must be a register; `bit` has no such form.
                let third = mnemonic != "bit"
                    && at + 2 < operands.len()
                    && matches!(
                        kind(&operands[at + 1]),
                        Kind::Memory(Memory::Indexed { .. })
                    );
                if third && register_code(&operands[at + 2]).is_none() {
                    return Err(ILLEGAL_DESTINATION);
                }
                let take = (if third { 3 } else { 2 }).min(operands.len() - at);
                out.push(group(&operands[at..at + take]));
                at += take;
            }
            out
        }
        _ => vec![group(operands)],
    })
}

/// What an operand is, as the fakes need to know.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    /// An 8-bit register.
    Byte,
    /// A register pair, lower case.
    Pair(String),
    /// Memory through a register.
    Memory(Memory),
    /// Anything else: a value or an address.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Memory {
    /// `(bc)`, `(de)`, `(hl)`, `(sp)` or `(c)`.
    Reg(String),
    /// `(ix+d)` or `(iy+d)`, with `d` as written after the register,
    /// sign included, or empty.
    Indexed { reg: String, disp: String },
}

fn kind(operand: &str) -> Kind {
    let lower = operand.to_ascii_lowercase();
    match lower.as_str() {
        "a" | "b" | "c" | "d" | "e" | "h" | "l" | "ixh" | "ixl" | "iyh" | "iyl" => Kind::Byte,
        "bc" | "de" | "hl" | "sp" | "ix" | "iy" | "af" => Kind::Pair(lower),
        _ => enclosed(operand).map_or(Kind::Other, |inner| {
            let inner = inner.trim();
            let low = inner.to_ascii_lowercase();
            match low.as_str() {
                "bc" | "de" | "hl" | "sp" | "c" => Kind::Memory(Memory::Reg(low)),
                _ if (low.starts_with("ix") || low.starts_with("iy"))
                    && inner[2..]
                        .trim_start()
                        .chars()
                        .next()
                        .is_none_or(|c| c == '+' || c == '-') =>
                {
                    Kind::Memory(Memory::Indexed {
                        reg: low[..2].to_owned(),
                        disp: inner[2..].trim().to_owned(),
                    })
                }
                _ => Kind::Other,
            }
        }),
    }
}

/// What is inside `operand`'s brackets, if a pair of `(` `)` or `[` `]`
/// encloses all of it.
fn enclosed(operand: &str) -> Option<&str> {
    let close = match operand.chars().next()? {
        '(' => ')',
        '[' => ']',
        _ => return None,
    };
    let mut depth = 0;
    for (at, c) in operand.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return (at + c.len_utf8() == operand.len() && c == close)
                        .then(|| &operand[1..at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// `(ix+d)` written for the byte `step` after it.
fn indexed(reg: &str, disp: &str, step: u8) -> String {
    match step {
        0 if disp.is_empty() => format!("({reg})"),
        0 => format!("({reg}{disp})"),
        _ => format!("({reg}{disp}+{step})"),
    }
}

/// An index register's half under the name the shared lowering knows:
/// SjASMPlus also writes `ixh` as `xh` or `hx`, and so on.
fn half(operand: &str) -> String {
    match operand.to_ascii_lowercase().as_str() {
        "xh" | "hx" => "ixh".to_owned(),
        "xl" | "lx" => "ixl".to_owned(),
        "yh" | "hy" => "iyh".to_owned(),
        "yl" | "ly" => "iyl".to_owned(),
        _ => operand.to_owned(),
    }
}

/// Whether `operand` is a register `ldi` or `ldd` has no fake for.
/// SjASMPlus's `OpCode_LDI` and `OpCode_LDD` read such a register alone and
/// assemble the plain instruction, ignoring it, then go on after a comma:
/// `ldd bc,de` is `ldd : ldd`, and `ldd bc,(hl),a` is `ldd` and then the
/// fake `ld (hl),a : dec hl`. `ldi` has fakes that move `bc`, `de` and
/// `hl`, so for it those three are not plain.
fn plain_step(mnemonic: &str, operand: &str) -> bool {
    match half(operand).to_ascii_lowercase().as_str() {
        "bc" | "de" | "hl" => mnemonic == "ldd",
        "sp" | "ix" | "iy" | "af" | "i" | "r" | "ixh" | "ixl" | "iyh" | "iyl" => true,
        _ => false,
    }
}

/// The high and low halves of a pair.
fn halves(pair: &str) -> (&'static str, &'static str) {
    match pair {
        "bc" => ("b", "c"),
        "de" => ("d", "e"),
        "hl" => ("h", "l"),
        "ix" => ("ixh", "ixl"),
        _ => ("iyh", "iyl"),
    }
}

/// A main 8-bit register's code in an opcode's low bits.
fn register_code(operand: &str) -> Option<u8> {
    Some(match operand.to_ascii_lowercase().as_str() {
        "b" => 0,
        "c" => 1,
        "d" => 2,
        "e" => 3,
        "h" => 4,
        "l" => 5,
        "a" => 7,
        _ => return None,
    })
}

/// `bc`, `de` or `hl`.
fn is_main(pair: &str) -> bool {
    matches!(pair, "bc" | "de" | "hl")
}

/// A pair a fake `ld` can load from or into.
fn is_loadable(pair: &str) -> bool {
    matches!(pair, "bc" | "de" | "hl" | "ix" | "iy")
}

/// A pair 16-bit arithmetic takes as its second operand.
fn is_wide(pair: &str) -> bool {
    matches!(pair, "bc" | "de" | "hl" | "sp")
}

/// A pair as it is named once `ex de,hl` has swapped `de` and `hl`.
fn swapped(pair: &str) -> &str {
    match pair {
        "de" => "hl",
        "hl" => "de",
        other => other,
    }
}

fn is_condition(word: &str) -> bool {
    matches!(
        word,
        "nz" | "z" | "nc" | "c" | "po" | "pe" | "p" | "m" | "ns" | "s"
    )
}

/// `ldi` or `ldd` with operands: a load, then `step` on the register it went
/// through, once for each byte. `ldi bc,(hl)` is
/// `ld c,(hl) : inc hl : ld b,(hl) : inc hl`.
fn step_fake(
    mnemonic: &str,
    step: &str,
    dest: &Kind,
    src: &Kind,
    ops: &[String],
) -> Option<Vec<Text>> {
    // Only `ldi` moves a pair: SjASMPlus refuses `ldd bc,(hl)`.
    let pairs = mnemonic == "ldi";
    let t = |m: &str, ops: &[&str]| -> Text {
        (m.to_owned(), ops.iter().map(|o| (*o).to_owned()).collect())
    };
    let through = |m: &Memory| match m {
        Memory::Reg(r) => r.clone(),
        Memory::Indexed { reg, .. } => reg.clone(),
    };
    let written = |m: &Memory| match m {
        Memory::Reg(r) => format!("({r})"),
        Memory::Indexed { reg, disp } => indexed(reg, disp, 0),
    };
    let byte_reg =
        |k: &Kind, op: &str| matches!(k, Kind::Byte) && !op.to_ascii_lowercase().starts_with('i');
    match (dest, src) {
        (Kind::Byte, Kind::Memory(m)) if byte_reg(dest, &ops[0]) => {
            let ok = match m {
                Memory::Reg(r) if r == "bc" || r == "de" => ops[0].eq_ignore_ascii_case("a"),
                Memory::Reg(r) => r == "hl",
                Memory::Indexed { .. } => true,
            };
            ok.then(|| vec![t("ld", &[&ops[0], &written(m)]), t(step, &[&through(m)])])
        }
        (Kind::Memory(m), Kind::Byte | Kind::Other) => {
            let ok = match m {
                Memory::Reg(r) if r == "bc" || r == "de" => ops[1].eq_ignore_ascii_case("a"),
                Memory::Reg(r) => r == "hl",
                Memory::Indexed { .. } => true,
            } && (matches!(src, Kind::Other) || byte_reg(src, &ops[1]));
            ok.then(|| vec![t("ld", &[&written(m), &ops[1]]), t(step, &[&through(m)])])
        }
        (Kind::Pair(p), Kind::Memory(m)) if pairs && is_main(p) => {
            let ok = match m {
                Memory::Reg(r) => r == "hl" && p != "hl",
                Memory::Indexed { .. } => true,
            };
            let (hi, lo) = halves(p);
            let (at, reg) = (written(m), through(m));
            ok.then(|| {
                vec![
                    t("ld", &[lo, &at]),
                    t(step, &[&reg]),
                    t("ld", &[hi, &at]),
                    t(step, &[&reg]),
                ]
            })
        }
        (Kind::Memory(m), Kind::Pair(p)) if pairs && is_main(p) => {
            let ok = match m {
                Memory::Reg(r) => r == "hl" && p != "hl",
                Memory::Indexed { .. } => true,
            };
            let (hi, lo) = halves(p);
            let (at, reg) = (written(m), through(m));
            ok.then(|| {
                vec![
                    t("ld", &[&at, lo]),
                    t(step, &[&reg]),
                    t("ld", &[&at, hi]),
                    t(step, &[&reg]),
                ]
            })
        }
        _ => None,
    }
}
