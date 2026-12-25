//! Directives, as SjASMPlus 1.24.0 reads them.
//!
//! Each rule follows the routine in SjASMPlus's `directives.cpp` or
//! `reader.cpp` it names, and was measured on SjASMPlus. A value too wide
//! for its place is handed on whole: the assembler keeps its low bits and
//! gives SjASMPlus's warning, as `check8`, `check16` and `check24` do. The
//! exceptions are where SjASMPlus checks a value other than the one it
//! writes, which lowering cuts down and warns of itself.

use crate::expand::ActiveLine;
use asm198x_ir::{DataRange, DeviceSpec, DiagSeverity, Expr as Ir, Operation};
use lang198x_syntax::{SyntaxToken, TextRange, TextSize};

use super::super::expr::{Known, Place, Problem};
use super::super::instruction::{low_byte, meaningful_tokens};
use super::super::{Item, Lowered, Warning};
use super::text;
use super::warnings::{fix_slashes, truncated};
use crate::ast::{self, Operand, View};
use crate::expand::sjasmplus::devices::{self, Device};
use crate::expand::sjasmplus::names;
use crate::kinds;
use crate::profile::Profile;

mod breakpoints;
mod cdt;
mod hex;
mod mmu;
mod nex;
mod output;
mod relocate;
mod save;
mod tap;
mod trd;

/// The most bytes, or values, one data line holds.
const MOST: usize = 128;

/// Lowers `line`'s `directive`, with its `label`, as SjASMPlus does.
pub(crate) fn lower(
    directive: &ast::Directive,
    label: Option<String>,
    profile: &Profile,
    known: &dyn Known,
    line: &ActiveLine,
    binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Lowered, Problem> {
    let (naming, device) = (line.naming(), line.device());
    // `label = value` has no word, only its `=`.
    let keyword =
        keyword(directive).ok_or_else(|| Problem::at(directive, "expected a directive"))?;
    let lowering = Lowering {
        directive,
        profile,
        known,
        operands: directive.operands().collect(),
    };
    let mut warned = Vec::new();
    let mut fixed = Vec::new();
    let mut wraps = Vec::new();
    let op = match keyword.trim_start_matches('.') {
        // `dirBYTE`, `dirDC` and `dirDZ`, through `getBytesWithCheck`.
        "DB" | "DEFB" | "DM" | "DEFM" | "BYTE" => lowering.bytes(0, Ending::None)?,
        "DC" => lowering.bytes(0, Ending::HighBit)?,
        "DZ" => lowering.bytes(0, Ending::Zero)?,
        // `dirABYTE`, `dirABYTEC` and `dirABYTEZ`: an offset, then bytes.
        "ABYTE" | "ABYTEC" | "ABYTEZ" => {
            let ending = match keyword.trim_start_matches('.') {
                "ABYTEC" => Ending::HighBit,
                "ABYTEZ" => Ending::Zero,
                _ => Ending::None,
            };
            lowering.offset_bytes(ending, &mut warned, &mut fixed)?
        }
        // `dirWORD`, `dirDWORD` and `dirD24`.
        "DW" | "DEFW" | "WORD" => Operation::Words(lowering.values("DW/DEFW/WORD")?),
        "DD" | "DEFD" | "DWORD" => sized(4, lowering.values("DWORD")?),
        "D24" => sized(3, lowering.values("D24")?),
        // `dirBLOCK`.
        "DS" | "DEFS" | "BLOCK" => match lowering.block(&mut warned)? {
            // A negative one moves the address back, and its label takes
            // the address before it.
            (back @ Operation::Org(_), _) => {
                let mut lowered = label_only(label);
                lowered.items.push(Item {
                    label: None,
                    op: Some(back),
                });
                return Ok(Lowered { warned, ..lowered });
            }
            (bytes, unfilled) => {
                wraps.extend(unfilled.then_some(0));
                bytes
            }
        },
        // `dirDH` and `dirDG`.
        "DH" | "DEFH" | "HEX" => lowering.hex()?,
        "DG" | "DEFG" => lowering.bits(&mut warned)?,
        // `dirASSERT`: one value, which must not be 0 on the last pass;
        // anything after a comma is skipped. The message is the line's text
        // from the value on, as SjASMPlus prints it.
        "ASSERT" => {
            let first = lowering
                .operands
                .first()
                .ok_or_else(|| Problem::at(directive, "[ASSERT] Syntax error"))?;
            Operation::Assert {
                cond: lowering.value(first)?,
                fatal: true,
                message: format!(
                    "[ASSERT] Assertion failed: {}",
                    lowering.text_after_keyword()
                ),
            }
        }
        // `dirMODULE` and `dirENDMODULE`: the runner changes the module
        // after the line; lowering refuses what SjASMPlus refuses.
        "MODULE" => return lowering.module(label),
        "ENDMODULE" | "ENDMOD" => {
            if naming.is_none_or(|naming| naming.module.is_empty()) {
                return Err(lowering.problem("ENDMODULE without MODULE"));
            }
            return Ok(label_only(label));
        }
        // `dirDISPLAY`: text printed on the last pass.
        "DISPLAY" => {
            let text = lowering.display()?;
            if text.is_empty() {
                return Ok(label_only(label));
            }
            Operation::Diagnose {
                severity: DiagSeverity::Note,
                message: text,
            }
        }
        // `dirDISP` and `dirENT`.
        "DISP" | "PHASE" | "TEXTAREA" => return lowering.displace(label, device),
        "ENT" | "DEPHASE" | "UNPHASE" | "ENDT" => return lowering.displaced(label),
        // `dirSAVESNA` and `dirSAVECPCSNA`.
        "SAVESNA" => return lowering.save_sna(label, device),
        "SAVECPCSNA" => return lowering.save_cpc_sna(label, device),
        // `dirSAVEDEV`, `dirSAVE3DOS` and `dirSAVEAMSDOS`.
        "SAVEDEV" => return lowering.save_dev(label, device),
        "SAVE3DOS" => return lowering.save_3dos(label, device),
        "SAVEAMSDOS" => return lowering.save_amsdos(label, device),
        // `dirEMPTYTRD` and `dirSAVETRD`.
        "EMPTYTRD" => return lowering.empty_trd(label),
        "SAVETRD" => return lowering.save_trd(label, device),
        // `dirSAVEHOB`.
        "SAVEHOB" => return lowering.save_hob(label, device),
        // `dirEMPTYTAP` and `dirSAVETAP`.
        "EMPTYTAP" => return lowering.empty_tap(label),
        "SAVETAP" => return lowering.save_tap(label, device),
        // `dirSAVECDT`.
        "SAVECDT" => return lowering.save_cdt(label, device),
        // `dirBPLIST` and `dirSETBREAKPOINT`.
        "BPLIST" => return lowering.breakpoint_list(label, device),
        "SETBP" | "SETBREAKPOINT" => return lowering.breakpoint(label),
        // `dirHEXOUT`, `dirHEXEND` and `dirEXPORT`.
        "HEXOUT" => return lowering.hex_out(label),
        "HEXEND" => return lowering.hex_end(label),
        "EXPORT" => return lowering.export(label),
        word @ ("OUTPUT" | "OUTEND" | "SIZE" | "FPOS" | "TAPOUT" | "TAPEND") => {
            return lowering.file_command(word, label);
        }
        // `dirORG`: the line's label takes the address before it.
        "ORG" => return lowering.org(label, device),
        // `@` before either keeps it from being read as part of the label,
        // and it is no directive of its own.
        "EQU" | "DEFL"
            if directive
                .keyword()
                .is_some_and(|w| w.text().starts_with('@')) =>
        {
            let word = directive.keyword().map(|w| w.text()[1..].to_owned());
            return Err(lowering.problem(format!(
                "Unrecognized instruction: {}{}",
                word.unwrap_or_default(),
                lowering.text_after_keyword().trim_end()
            )));
        }
        // `EQU` defines a name once; `DEFL` and `=` again and again.
        "EQU" | "DEFL" | "=" => return lowering.assignment(keyword.trim_start_matches('.'), label),
        // `dirALIGN`.
        "ALIGN" => {
            if !lowering.operands.is_empty() && known.place(Place::Relocating).is_some() {
                warned.push(Warning::RelocatedAlign);
            }
            lowering.align()?
        }
        // `relocate.cpp`.
        "RELOCATE_START" => return lowering.relocate_start(label),
        "RELOCATE_END" => return lowering.relocate_end(label),
        "RELOCATE_TABLE" => return lowering.relocate_table(label),
        // `dirENDS`: the runner reads a structure's `ENDS` itself, so one
        // reaching here has no `STRUCT` open. `STRUCT` never does.
        "ENDS" => {
            return Err(Problem::at(
                directive,
                "[ENDS] End structure without structure",
            ));
        }
        // `dirDEVICE`, `dirSLOT` and `dirPAGE`. The runner keeps the device
        // from line to line.
        "DEVICE" => lowering.device(line.defined_devices())?,
        "SLOT" | "PAGE" | "MMU" => {
            let word = keyword.trim_start_matches('.');
            let Some(device) = device else {
                return Ok(Lowered {
                    warned: vec![Warning::DeviceOnly(word.to_owned())],
                    ..label_only(label)
                });
            };
            if word == "MMU" {
                return lowering.mmu(label, device);
            }
            if word == "SLOT" {
                lowering.slot(device)?
            } else {
                let page = lowering.one("Syntax error in <page_number>")?;
                lowering.page(word, page, device)?
            }
        }
        // `dirINCBIN`.
        "INCBIN" | "BINARY" | "INSERT" => lowering.incbin(binaries, &mut warned)?,
        // `dirINCHOB`.
        "INCHOB" => lowering.inchob(binaries, &mut warned)?,
        // `dirINCTRD`.
        "INCTRD" => lowering.inctrd(binaries, &mut warned)?,
        // The words that write files once the assembly is finished. Each
        // but `SAVENEX`, which the engine checks for the Next, needs a
        // device.
        // `dirSAVECPR` asks for the Amstrad Plus by name.
        "SAVECPR" if device.is_none_or(|device| device.name != "AMSTRADCPCPLUS") => {
            return Err(lowering.problem("[SAVECPR] is allowed only in AMSTRADCPCPLUS device mode"));
        }
        "SAVEBIN" | "SAVECPR" | "CSPECTMAP" | "LABELSLIST" => {
            let word = keyword.trim_start_matches('.');
            if device.is_none() {
                return Err(lowering.problem(format!(
                    "{word} only allowed in real device emulation mode (See DEVICE)"
                )));
            }
            let op = match word {
                "SAVEBIN" => lowering.save_bin()?,
                "SAVECPR" => lowering.save_cpr()?,
                _ => lowering.symbol_map(word)?,
            };
            save::fixed_names(op, &mut warned)
        }
        // `dirSAVENEX`.
        "SAVENEX" => match lowering.nex_step(label.as_ref(), device, binaries)? {
            Some(lowered) => return Ok(lowered),
            None => save::fixed_names(lowering.save_nex()?, &mut warned),
        },
        "SLDOPT" => {
            lowering.sld_opt()?;
            return Ok(label_only(label));
        }
        // `dirEND`: the value after it, if any, is where the program
        // starts. The runner stops reading there.
        "END" if lowering.operands.is_empty() => return Ok(label_only(label)),
        "END" => Operation::Entry(lowering.value(lowering.one("[END] Syntax error")?)?),
        _ => {
            return Err(Problem::not_yet(
                directive,
                format!("`{keyword}` is not lowered yet"),
            ));
        }
    };
    Ok(Lowered {
        warned,
        fixed,
        wraps,
        ..Lowered::of(vec![Item {
            label,
            op: Some(op),
        }])
    })
}

/// The directive's word in capitals, or `=`.
fn keyword(directive: &ast::Directive) -> Option<String> {
    let assignment = meaningful_tokens(directive.syntax())
        .first()
        .is_some_and(|token| token.kind() == kinds::EQ);
    if assignment {
        return Some("=".to_owned());
    }
    let word = directive.keyword()?;
    Some(super::bare(word.text()).to_ascii_uppercase())
}

/// Whether `directive` gives the line's label a value of its own.
pub(crate) fn assigns(directive: &ast::Directive) -> bool {
    keyword(directive)
        .is_some_and(|word| matches!(word.trim_start_matches('.'), "EQU" | "DEFL" | "="))
}

/// The line's label alone, if it has one.
pub(crate) fn label_only(label: Option<String>) -> Lowered {
    Lowered::of(
        label
            .map(|name| Item {
                label: Some(name),
                op: None,
            })
            .into_iter()
            .collect(),
    )
}

/// `width` bytes for each of `values`, low byte first.
fn sized(width: u8, values: Vec<Ir>) -> Operation {
    Operation::Sized {
        width,
        big_endian: false,
        range: DataRange::SignedOrUnsigned,
        values,
    }
}

/// What a byte list ends with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Nothing more.
    None,
    /// Bit 7 set in each string's last byte, as `DC` sets it.
    HighBit,
    /// A 0 after the last byte, as `DZ` writes it.
    Zero,
}

struct Lowering<'a> {
    directive: &'a ast::Directive,
    profile: &'a Profile,
    known: &'a dyn Known,
    operands: Vec<Operand>,
}

impl Lowering<'_> {
    fn problem(&self, message: impl Into<String>) -> Problem {
        Problem::at(self.directive, message)
    }

    /// The value of `operand`, with SjASMPlus's meaning.
    fn value(&self, operand: &Operand) -> Result<Ir, Problem> {
        let expr = operand
            .expr()
            .ok_or_else(|| self.problem("Expression expected"))?;
        super::expr::lower(&expr, self.profile, self.known)
    }

    /// The value of `ir` now, which SjASMPlus needs as it reads the line:
    /// on its last pass a name not defined is "Label not found".
    /// A division by zero is 0, as SjASMPlus's `ParseExpMul` makes it, and
    /// is refused only in the last pass.
    fn required(&self, ir: &Ir) -> Result<i64, Problem> {
        let (ir, divided) = super::expr::zero_divisions(ir, &|rhs| self.fold(rhs));
        if divided && self.known.last_pass() {
            return Err(self.problem("Division by zero"));
        }
        let ir = &ir;
        let missing = std::cell::RefCell::new(None);
        let value = |name: &str| {
            let value = self.known.value(name);
            if value.is_none() {
                missing.borrow_mut().get_or_insert_with(|| name.to_owned());
            }
            value
        };
        ir.eval_with(&value, self.known.pc(), 0)
            .map_err(|error| match missing.into_inner() {
                Some(name) => self.problem(format!("Label not found: {name}")),
                None => self.problem(error.message),
            })
    }

    /// The value of `ir` now, if everything it uses is known.
    fn fold(&self, ir: &Ir) -> Option<i64> {
        ir.eval_with(&|name| self.known.value(name), self.known.pc(), 0)
            .ok()
    }

    /// Fails where an operand is empty, as SjASMPlus's `Expression
    /// expected` does: none at all, or one between commas or after the
    /// last.
    fn every_operand(&self) -> Result<(), Problem> {
        let empty = self.operands.is_empty()
            || self
                .operands
                .iter()
                .any(|operand| meaningful_tokens(operand.syntax()).is_empty());
        if empty {
            return Err(self.problem("Expression expected"));
        }
        Ok(())
    }

    /// Fails unless there is exactly one operand, as SjASMPlus's
    /// `Unexpected` refuses anything after it; `missing` is its message
    /// for none.
    fn one(&self, missing: &str) -> Result<&Operand, Problem> {
        match self.operands.as_slice() {
            [] => Err(self.problem(missing)),
            [only] => Ok(only),
            [_, rest @ ..] => Err(self.problem(format!(
                "Unexpected: ,{}",
                rest.iter()
                    .map(|operand| operand.syntax().text().to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ))),
        }
    }

    /// `dirDISPLAY`: strings and values separated by commas, each value
    /// printed as the option before it asks, `/H` hex by default, `/D`
    /// decimal, `/A` both, `/B` binary or `/C` a character, and the option
    /// then back to hex. The values are SjASMPlus's on its last pass, the
    /// only pass it prints on, so they are needed as the line is read. The
    /// text stops at its first NUL, as SjASMPlus's buffer does.
    fn display(&self) -> Result<String, Problem> {
        use std::fmt::Write;
        let mut text = String::new();
        let mut mode = 'H';
        for piece in display_pieces(&self.raw_text()) {
            let piece = piece.trim();
            if piece.is_empty() {
                return Err(self.problem("[DISPLAY] Expression expected"));
            }
            if let Some(option) = piece.strip_prefix('/') {
                let mut chars = option.chars();
                match (chars.next().map(|c| c.to_ascii_uppercase()), chars.next()) {
                    (Some(chosen @ ('A' | 'D' | 'H' | 'B' | 'C')), None) => mode = chosen,
                    (Some('L' | 'T'), None) => {}
                    _ => {
                        return Err(self
                            .problem(format!("[DISPLAY] Syntax error, unknown option: {piece}")));
                    }
                }
                continue;
            }
            if piece.starts_with(['"', '\'']) {
                let bytes =
                    text::bytes(piece).ok_or_else(|| self.problem("[DISPLAY] Syntax error"))?;
                text.push_str(&crate::source_bytes::text(&bytes));
                continue;
            }
            let expr = one_expression(piece, self.profile)
                .ok_or_else(|| self.problem("[DISPLAY] Syntax error"))?;
            let value = self.required(&super::expr::lower(&expr, self.profile, self.known)?)?;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let value = value as u32;
            let _ = match mode {
                'D' => write!(text, "{value}"),
                'A' => write!(text, "0x{value:04X}, {value}"),
                'B' => write!(text, "%{:04b}'{:04b}", (value >> 4) & 15, value & 15),
                'C' if (32..127).contains(&(value & 255)) => {
                    write!(text, "'{}'", char::from((value & 255) as u8))
                }
                'C' => write!(text, "'\\x{:02X}'", value & 255),
                _ => write!(text, "0x{value:04X}"),
            };
            mode = 'H';
        }
        if let Some(nul) = text.find('\0') {
            text.truncate(nul);
        }
        Ok(crate::source_bytes::shown(&text).into_owned())
    }

    /// `dirMODULE`: one name, without dots.
    fn module(&self, label: Option<String>) -> Result<Lowered, Problem> {
        if names::module_named(self.directive).is_some() {
            return Ok(label_only(label));
        }
        let written = self.raw_text();
        Err(if written.is_empty() {
            self.problem("[MODULE] Syntax error in <name>")
        } else {
            self.problem(format!(
                "[MODULE] Dots not allowed in <module_name>: {written}"
            ))
        })
    }

    /// `dirORG`: an address SjASMPlus needs as it reads the line. The
    /// line's label is defined first, at the address before.
    fn org(&self, label: Option<String>, device: Option<&Device>) -> Result<Lowered, Problem> {
        // `ORG address,page` is an `ORG` and then a `PAGE`.
        let (address, page) = match (self.operands.as_slice(), device) {
            ([address, page], Some(device)) => (address, Some((page, device))),
            _ => (self.one("[ORG] Syntax error in <address>:")?, None),
        };
        let address = self.required(&self.value(address)?)?;
        // `check16u`: an address outside 0 to $FFFF is cut to 16 bits, with
        // a warning, as `dirORG` does with no `--longptr`.
        let warned = if (0..=0xFFFF).contains(&address) {
            Vec::new()
        } else {
            vec![Warning::Truncated {
                value: address,
                bits: 16,
            }]
        };
        let address = address & 0xFFFF;
        let mut items: Vec<Item> = label
            .map(|name| Item {
                label: Some(name),
                op: None,
            })
            .into_iter()
            .collect();
        items.push(Item {
            label: None,
            op: Some(Operation::Org(Ir::Num(address))),
        });
        if let Some((page, device)) = page {
            if meaningful_tokens(page.syntax()).is_empty() {
                return Err(self.problem("Syntax error in <page_number>"));
            }
            items.push(Item {
                label: None,
                op: Some(self.page("ORG", page, device)?),
            });
        }
        Ok(Lowered {
            warned,
            ..Lowered::of(items)
        })
    }

    /// `DISP address[, page]`: the lines up to `ENT` are assembled for
    /// `address`, and their bytes go on where they were going.
    fn displace(&self, label: Option<String>, device: Option<&Device>) -> Result<Lowered, Problem> {
        if self.known.place(Place::Address).is_some() {
            return Ok(Lowered {
                warned: vec![Warning::DisplacedTwice],
                ..label_only(label)
            });
        }
        let (address, page) = match self.operands.as_slice() {
            [] => return Err(self.problem("[DISP] Syntax error in <address>:")),
            [address] => (address, None),
            [address, page] => (address, Some(page)),
            _ => return Err(self.problem("Unexpected: ,")),
        };
        let given = self.value(address)?;
        let address = self.required(&given)?;
        let page = match (page, device) {
            (None, _) => None,
            (Some(_), None) => {
                return Err(self.problem("[DISP] <page number> is accepted only in device mode"));
            }
            (Some(page), Some(device)) => {
                let page = self.required(&self.value(page)?)?;
                if !(0..i64::from(device.pages)).contains(&page) {
                    return Err(
                        self.problem(format!("[DISP] <page number> is out of range: {page}"))
                    );
                }
                Some(page)
            }
        };
        let warned = if (0..=0xFFFF).contains(&address) {
            Vec::new()
        } else {
            vec![Warning::Truncated {
                value: address,
                bits: 16,
            }]
        };
        let mut lowered = label_only(label);
        lowered.items.push(Item {
            label: None,
            op: Some(Operation::PseudoPc(Some(Ir::Num(address & 0xFFFF)))),
        });
        Ok(Lowered {
            warned,
            displaced_page: page,
            displaces: Some(given),
            ..lowered
        })
    }

    /// `ENT`: the end of a `DISP` block. Its label is still in the block.
    fn displaced(&self, label: Option<String>) -> Result<Lowered, Problem> {
        if self.known.place(Place::Address).is_none() {
            return Err(self.problem("ENT should be after DISP"));
        }
        if let Some(extra) = self.operands.first() {
            return Err(self.problem(format!("Unexpected: {}", extra.syntax().text())));
        }
        let mut lowered = label_only(label);
        lowered.items.push(Item {
            label: None,
            op: Some(Operation::PseudoPc(None)),
        });
        Ok(lowered)
    }

    /// `name EQU value`, `name DEFL value` or `name = value`: the name the
    /// line's label gives takes the value, once for `EQU`, and again on
    /// each line for the others.
    fn assignment(&self, keyword: &str, label: Option<String>) -> Result<Lowered, Problem> {
        let Some(name) = label else {
            return Err(self.problem(format!("Unrecognized instruction: {keyword}")));
        };
        // A temporary label is named `number:n`.
        if let Some((number, _)) = name.split_once(':') {
            return Err(self.problem(format!(
                "Number labels are allowed as address labels only, not for DEFL/=/EQU: {number}"
            )));
        }
        // `EQU value,page` gives the label a page. -1 is none.
        let (value, page) = match self.operands.as_slice() {
            [value, page] if keyword == "EQU" => {
                let page = self.required(&self.value(page)?)?;
                (value, (page != -1).then_some(page))
            }
            _ => (self.one("Expression error:")?, None),
        };
        let value = self.value(value)?;
        let op = if keyword == "EQU" {
            Operation::Equ(value)
        } else {
            Operation::Set(value)
        };
        Ok(Lowered {
            label_page: page,
            ..Lowered::of(vec![Item {
                label: Some(name),
                op: Some(op),
            }])
        })
    }

    /// `dirALIGN`: a power of two from 1 to 32768, 4 if none is given, and
    /// a fill byte. Both are needed as the line is read. Without a fill,
    /// SjASMPlus skips the bytes, which a raw file holds as zeros.
    fn align(&self) -> Result<Operation, Problem> {
        if self.operands.len() > 2 {
            return Err(self.problem("Unexpected: after the fill byte"));
        }
        let text = self.raw_text();
        let modulus = match self.operands.first() {
            Some(operand) => self.required(&self.value(operand)?)?,
            None => 4,
        };
        if !(1..=32768).contains(&modulus) || modulus & (modulus - 1) != 0 {
            return Err(self.problem(format!("[ALIGN] Illegal align: {text}")));
        }
        let fill = match self.operands.get(1) {
            Some(operand) => {
                let fill = self.required(&self.value(operand)?)?;
                let byte = u8::try_from(fill).map_err(|_| {
                    self.problem(format!("[ALIGN] Illegal align fill-byte: {text}"))
                })?;
                vec![byte]
            }
            None => Vec::new(),
        };
        Ok(Operation::AlignTo { modulus, fill })
    }

    /// `dirWORD`, `dirDWORD` and `dirD24`: each operand a value, at most
    /// 128 of them.
    fn values(&self, name: &str) -> Result<Vec<Ir>, Problem> {
        self.every_operand()?;
        if self.operands.len() > MOST {
            return Err(self.problem(format!("Over 128 values in {name}. Values over")));
        }
        self.operands
            .iter()
            .map(|operand| self.value(operand))
            .collect()
    }

    /// `GetBytes`, then `getBytesWithCheck`: each operand a string's bytes
    /// or a value's low byte, with `add` added to each.
    fn bytes(&self, add: i64, ending: Ending) -> Result<Operation, Problem> {
        Ok(Operation::Bytes(self.byte_list(
            &self.operands,
            add,
            ending,
            &mut Vec::new(),
        )?))
    }

    /// The bytes `operands` stand for, as `GetBytes` reads them. A value
    /// is handed on whole, so the assembler cuts it with `check8`'s
    /// warning, unless `add` is not 0: then SjASMPlus checks the value but
    /// writes the sum, so the sum is cut here and the value's warning
    /// given here, into `warned`.
    fn byte_list(
        &self,
        operands: &[Operand],
        add: i64,
        ending: Ending,
        warned: &mut Vec<Warning>,
    ) -> Result<Vec<Ir>, Problem> {
        if operands.is_empty()
            || operands
                .iter()
                .any(|operand| meaningful_tokens(operand.syntax()).is_empty())
        {
            return Err(self.problem("Expression expected"));
        }
        let mut bytes = Vec::new();
        for operand in operands {
            if let Some((token, string, more)) = data_string(operand) {
                // `GetBytes` reads the string, then wants a comma or the end.
                if more {
                    return Err(self.problem("Unexpected text after a string"));
                }
                let start = bytes.len();
                bytes.extend(string.iter().map(|&b| Ir::Num((i64::from(b) + add) & 0xFF)));
                // A single character in apostrophes is not a string to
                // `DC`, though it is written as one.
                let apostrophes = token.text().starts_with('\'');
                if ending == Ending::HighBit
                    && bytes.len() > start + usize::from(apostrophes)
                    && let Some(Ir::Num(last)) = bytes.last_mut()
                {
                    *last |= 0x80;
                }
                continue;
            }
            let value = self.value(operand)?;
            if add == 0 {
                bytes.push(value);
                continue;
            }
            if let Some(known) = self.fold(&value) {
                warned.extend(truncated(known, 8));
            }
            bytes.push(low_byte(Ir::Bin(
                asm198x_ir::BinOp::Add,
                Box::new(value),
                Box::new(Ir::Num(add)),
            )));
        }
        if bytes.len() > MOST {
            return Err(self.problem("Over 128 bytes defined in single DB/DC/... Values over"));
        }
        if bytes.is_empty() {
            return Err(self.problem("no arguments"));
        }
        if ending == Ending::Zero {
            bytes.push(Ir::Num(0));
        }
        Ok(bytes)
    }

    /// `dirABYTE` and its kin: the offset is the expression the first
    /// operand starts with, which ends where a second expression starts,
    /// and the bytes are the rest. SjASMPlus warns of an offset too wide
    /// for a byte and keeps its low byte.
    fn offset_bytes(
        &self,
        ending: Ending,
        warned: &mut Vec<Warning>,
        fixed: &mut Vec<Ir>,
    ) -> Result<Operation, Problem> {
        let text = self.raw_text();
        let (offset, rest) = split_offset(&text, self.profile)
            .ok_or_else(|| self.problem("ABYTE <offset> <bytes>: parsing <offset> failed"))?;
        let offset_ir = super::expr::lower(&offset, self.profile, self.known)?;
        let add = self.required(&offset_ir)?;
        warned.extend(truncated(add, 8));
        fixed.push(offset_ir);
        let operands =
            reparse(&rest, self.profile).ok_or_else(|| self.problem("Expression expected"))?;
        Ok(Operation::Bytes(self.byte_list(
            &operands,
            add & 0xFF,
            ending,
            warned,
        )?))
    }

    /// `dirBLOCK`: a count, needed as the line is read, then bytes as
    /// `DB` reads them; the last byte fills the rest. Bytes past the count
    /// are dropped, with SjASMPlus's warning. Also gives whether no byte
    /// was left to fill, for which `EmitBlock` cuts the address to 16 bits.
    fn block(&self, warned: &mut Vec<Warning>) -> Result<(Operation, bool), Problem> {
        self.every_operand()?;
        let (count, init) = self
            .operands
            .split_first()
            .ok_or_else(|| self.problem("[BLOCK] Syntax Error in <length>"))?;
        let count = self.required(&self.value(count)?)?;
        if count < 0 {
            // `dirBLOCK` moves the address back and writes nothing.
            warned.push(Warning::NegativeBlock);
            if !init.is_empty() {
                self.byte_list(init, 0, Ending::None, &mut Vec::new())?;
                warned.push(Warning::NegativeBlockFill(count));
            }
            let pc = self.known.pc().unwrap_or(0);
            return Ok((Operation::Org(Ir::Num((pc + count) & 0xFFFF)), false));
        }
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        if self.known.most_bytes().is_some_and(|most| count > most) {
            return Err(self.problem("the block is over the byte budget"));
        }
        let mut bytes = if init.is_empty() {
            Vec::new()
        } else {
            self.byte_list(init, 0, Ending::None, &mut Vec::new())?
        };
        if bytes.len() > count {
            warned.push(Warning::ShortBlock(count));
            bytes.truncate(count);
        }
        let unfilled = bytes.len() == count;
        let fill = bytes.last().cloned().map_or(Ir::Num(0), low_byte);
        bytes.resize(count, fill);
        Ok((Operation::Bytes(bytes), unfilled))
    }

    /// `GetBytesHexaText`: pairs of hex digits, in quotes or not, with
    /// spaces between bytes, at most 128 bytes, in one or more operands.
    fn hex(&self) -> Result<Operation, Problem> {
        let mut bytes = Vec::new();
        for part in split_commas(&self.raw_text()) {
            let digits = self.delimited(part)?;
            if digits.trim().is_empty() {
                return Err(self.problem("no arguments"));
            }
            let mut chars = digits.chars();
            while let Some(high) = chars.next() {
                if high == ' ' || high == '\t' {
                    continue;
                }
                let low = chars.next();
                let byte = match (high.to_digit(16), low.and_then(|c| c.to_digit(16))) {
                    (Some(high), Some(low)) => high * 16 + low,
                    (Some(_), None) if low.is_none_or(char::is_whitespace) => {
                        return Err(self.problem(format!("Missing next digit: {part}")));
                    }
                    _ => return Err(self.problem(format!("Digit not in base: {part}"))),
                };
                if bytes.len() == MOST {
                    return Err(self.problem("Over 128 bytes defined in DH/DEFH/HEX. Values over"));
                }
                bytes.push(Ir::Num(i64::from(byte)));
            }
        }
        Ok(Operation::Bytes(bytes))
    }

    /// `GetBits`: eight characters a byte, in quotes or not, spaces
    /// skipped; `-`, `.` and `_` are 0 and anything else is 1. Unquoted,
    /// the bits run to the end of the line.
    fn bits(&self, warned: &mut Vec<Warning>) -> Result<Operation, Problem> {
        let text = self.raw_text();
        let pattern = if text.starts_with(['"', '\'']) {
            self.delimited(&text)?
        } else {
            text.as_str()
        };
        let mut chars = pattern
            .chars()
            .filter(|c| *c != ' ' && *c != '\t')
            .peekable();
        let mut bytes = Vec::new();
        // The first character a 1 was written with, and whether another
        // was seen, as `GetBits` tracks them.
        let mut one = None;
        while chars.peek().is_some() {
            if bytes.len() == MOST {
                return Err(self.problem("Over 128 bytes defined in DG. Bits over"));
            }
            let mut value = 0i64;
            for _ in 0..8 {
                let Some(c) = chars.next() else {
                    return Err(self.problem("[DG] byte needs eight characters"));
                };
                let set = !matches!(c, '-' | '.' | '_');
                if set {
                    match one {
                        None => one = Some(c),
                        Some(first) if first != c && !warned.contains(&Warning::DgOnes) => {
                            warned.push(Warning::DgOnes);
                        }
                        _ => {}
                    }
                    if c == '0' && !warned.contains(&Warning::DgZero) {
                        warned.push(Warning::DgZero);
                    }
                }
                value = value << 1 | i64::from(set);
            }
            bytes.push(Ir::Num(value));
        }
        if bytes.is_empty() {
            return Err(self.problem("no arguments"));
        }
        Ok(Operation::Bytes(bytes))
    }

    /// What quotes around `part` hold, or `part` itself if it has none.
    /// Anything after the closing quote is refused, as SjASMPlus's
    /// `Unexpected` refuses it.
    fn delimited<'t>(&self, part: &'t str) -> Result<&'t str, Problem> {
        let part = part.trim();
        let Some(quote) = part.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            return Ok(part);
        };
        let inner = &part[1..];
        let close = inner
            .find(quote)
            .ok_or_else(|| self.problem("No closing delimiter"))?;
        if !inner[close + 1..].trim().is_empty() {
            return Err(self.problem(format!("Unexpected: {}", inner[close + 1..].trim())));
        }
        Ok(&inner[..close])
    }

    /// The text after the keyword exactly as written, its leading space
    /// included, as SjASMPlus quotes it in a message.
    /// `DEVICE name[, ramtop]`: `NONE`, a device built in, or one of those
    /// `defined`, which may be further on until the last pass. RAMTOP, which
    /// only sets up a Spectrum's memory for a snapshot, must be $5D00 to
    /// $FFFF, or -1.
    fn device(&self, defined: &devices::Defined) -> Result<Operation, Problem> {
        let name = self
            .operands
            .first()
            .map(|operand| operand.syntax().text().trim().to_owned())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| self.problem("[DEVICE] Syntax error in <deviceid>"))?;
        if let Some(ramtop) = self.operands.get(1) {
            let ramtop = self.required(&self.value(ramtop)?)?;
            if !(0x5D00..=0xFFFF).contains(&ramtop) && ramtop != -1 {
                return Err(self.problem(format!(
                    "[DEVICE] valid range for RAMTOP is $5D00..$FFFF: {ramtop}"
                )));
            }
        }
        if self.operands.len() > 2 {
            return Err(self.problem("Unexpected: after RAMTOP"));
        }
        match devices::named(&name, defined) {
            devices::Named::None => Ok(Operation::Device(None)),
            devices::Named::Device(device, _) => Ok(Operation::Device(Some(DeviceSpec {
                name: device.name.to_string(),
                pages: device.pages as usize,
                slots: device.slots as usize,
                slot_size: device.slot_size as usize,
            }))),
            devices::Named::Unknown if !self.known.last_pass() => Ok(Operation::Device(None)),
            devices::Named::Unknown => {
                Err(self.problem(format!("[DEVICE] Invalid parameter: {name}")))
            }
        }
    }

    /// `SLOT n`: a slot number, or a slot's exact start address.
    fn slot(&self, device: &Device) -> Result<Operation, Problem> {
        let value =
            self.required(&self.value(self.one("[SLOT] Syntax error in <slot_number>")?)?)?;
        let slot = device.slot(value);
        if !(0..i64::from(device.slots)).contains(&slot) {
            return Err(self.problem(format!(
                "[SLOT] Slot number must be in range 0..{}, or exact starting address of slot",
                device.slots - 1
            )));
        }
        Ok(Operation::DeviceSlot(Ir::Num(slot)))
    }

    /// `PAGE n`, or the page `ORG` gives: what the current slot shows.
    fn page(&self, word: &str, page: &Operand, device: &Device) -> Result<Operation, Problem> {
        let page = self.required(&self.value(page)?)?;
        if !(0..i64::from(device.pages)).contains(&page) {
            return Err(self.problem(format!(
                "[{word}] Page number must be in range 0..{}: {page}",
                device.pages - 1
            )));
        }
        Ok(Operation::DevicePage(Ir::Num(page)))
    }

    /// `INCBIN "file"[, offset[, length]]`, as `BinIncFile` reads it: a
    /// negative offset counts from the end, a negative length leaves that
    /// many bytes off the end, and no length means to the end.
    fn incbin(
        &self,
        binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        warned: &mut Vec<Warning>,
    ) -> Result<Operation, Problem> {
        let (name, rest) = self.file_name()?;
        let name = fix_slashes(name, true, warned);
        let pieces = self.after_name(&rest)?;
        if pieces.len() > 2 {
            return Err(self.problem("Unexpected: after <length>"));
        }
        let given = |index: usize, what: &str| -> Result<Option<i64>, Problem> {
            match pieces.get(index).map(|piece| piece.trim()) {
                None | Some("") => Ok(None),
                Some(piece) => self
                    .expression_text(piece)
                    .and_then(|ir| self.required(&ir))
                    .map(Some)
                    .map_err(|_| self.problem(format!("[INCBIN] Syntax error in <{what}>"))),
            }
        };
        let offset = given(0, "offset")?.unwrap_or(0);
        let length = given(1, "length")?;
        let data = binaries(&name).ok_or_else(|| {
            let message = format!("opening file: {name}");
            Problem {
                range: self.name_range(),
                ..self.problem(message)
            }
        })?;
        let total = i64::try_from(data.len()).unwrap_or(i64::MAX);
        let offset = if offset < 0 { offset + total } else { offset };
        self.included(&name, &data, offset, length, warned)
    }

    /// `length` bytes of the file `name` from `offset` on, or all of the rest.
    /// A negative length leaves that many off the end.
    fn included(
        &self,
        name: &str,
        data: &[u8],
        offset: i64,
        length: Option<i64>,
        warned: &mut Vec<Warning>,
    ) -> Result<Operation, Problem> {
        let total = i64::try_from(data.len()).unwrap_or(i64::MAX);
        let length = match length {
            Some(length) if length < 0 => length + total - offset,
            Some(length) => length,
            None => total - offset,
        };
        if offset < 0 || length < 0 || total < offset + length {
            return Err(self.problem(format!("file too short: {name}")));
        }
        if length == 0 {
            warned.push(Warning::NoData);
        }
        let (Ok(start), Ok(end)) = (usize::try_from(offset), usize::try_from(offset + length))
        else {
            return Err(self.problem(format!("file too short: {name}")));
        };
        Ok(Operation::Bytes(
            data[start..end]
                .iter()
                .map(|&byte| Ir::Num(i64::from(byte)))
                .collect(),
        ))
    }

    /// `INCHOB "file"[,offset[,length]]`: the data in a Hobeta file, which is
    /// a TR-DOS file behind a header of 17 bytes. The header's name and type
    /// take 9 bytes and its start address 2, so the length of the data is at
    /// 11, low byte first (*comp.sys.sinclair ZX Spectrum FAQ: File Formats*,
    /// 2 May 2000, "Hobeta"). SjASMPlus doesn't look at the checksum.
    fn inchob(
        &self,
        binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        warned: &mut Vec<Warning>,
    ) -> Result<Operation, Problem> {
        const HEADER: i64 = 17;
        let (name, rest) = self.file_name()?;
        let name = fix_slashes(name, true, warned);
        let pieces = self.after_name(&rest)?;
        let given = |piece: &str| -> Result<i64, Problem> {
            if piece.is_empty() {
                return Err(self.problem("[INCHOB] Syntax error"));
            }
            match self.required(&self.expression_text(piece)?)? {
                value if value < 0 => Err(self.problem("[INCHOB] Negative values are not allowed")),
                value => Ok(value),
            }
        };
        let (offset, length) = match pieces.as_slice() {
            [] => (0, None),
            [offset] => (given(offset)?, None),
            ["", length] => (0, Some(given(length)?)),
            [offset, length] => (given(offset)?, Some(given(length)?)),
            [_, _, more @ ..] => {
                return Err(self.problem(format!("Unexpected: ,{}", more.join(","))));
            }
        };
        let at_name = |message: String| Problem {
            range: self.name_range(),
            ..self.problem(message)
        };
        let data = binaries(&name)
            .ok_or_else(|| at_name(format!("[INCHOB] Error opening file: {name}")))?;
        let Some(&[low, high]) = data.get(11..13) else {
            return Err(at_name(format!(
                "[INCHOB] Hobeta file has wrong format: {name}"
            )));
        };
        let length = length.unwrap_or(i64::from(u16::from_le_bytes([low, high])) - offset);
        self.included(&name, &data, offset + HEADER, Some(length), warned)
    }

    /// The value of `text`, an expression written where the parser kept
    /// only tokens, read as SjASMPlus reads any value.
    fn expression_text(&self, text: &str) -> Result<Ir, Problem> {
        let parse = crate::parse(&format!(" db {text}\n"), *self.profile)
            .map_err(|error| self.problem(format!("{error:?}")))?;
        if let Some(diagnostic) = parse.diagnostics().first() {
            return Err(self.problem(diagnostic.message().to_owned()));
        }
        let operand = ast::SourceFile::cast(parse.tree().root())
            .and_then(|file| file.lines().next())
            .and_then(|line| match line.statement() {
                Some(ast::Statement::Directive(directive)) => directive.operands().next(),
                _ => None,
            })
            .ok_or_else(|| self.problem("Expression expected"))?;
        self.value(&operand).map_err(|problem| Problem {
            range: self.directive.syntax().text_range(),
            ..problem
        })
    }

    fn text_after_keyword(&self) -> String {
        let whole = self.directive.syntax().text();
        let after = self.directive.keyword().map_or(0, |keyword| {
            keyword.text_range().end().to_usize()
                - self.directive.syntax().text_range().start().to_usize()
        });
        whole.get(after..).unwrap_or_default().trim_end().to_owned()
    }

    /// Where the text after the keyword is.
    fn name_range(&self) -> TextRange {
        let whole = self.directive.syntax().text_range();
        let text = self.text_after_keyword();
        let blanks = text.len() - text.trim_start().len();
        self.directive
            .keyword()
            .and_then(|keyword| keyword.text_range().end().get().checked_add(blanks as u32))
            .and_then(|start| TextRange::new(TextSize::new(start), whole.end()))
            .unwrap_or(whole)
    }

    /// The text after the keyword, as written, comments aside.
    fn raw_text(&self) -> String {
        self.text_after_keyword().trim_start().to_owned()
    }
}

/// The string that starts `operand` and stands alone in it, with its
/// bytes, as `GetBytes` reads one: a string followed by more expression,
/// such as `"a"+1`, is a value instead, if it has one byte.
fn data_string(operand: &Operand) -> Option<(SyntaxToken, Vec<u8>, bool)> {
    let tokens = meaningful_tokens(operand.syntax());
    let first = tokens.first().filter(|t| t.kind() == kinds::STRING)?;
    let bytes = text::bytes(first.text())?;
    let more = tokens.len() > 1;
    if bytes.len() == 1 && more {
        return None;
    }
    Some((first.clone(), bytes, more))
}

/// `DISPLAY`'s text split at the commas outside strings. An apostrophe
/// after a letter or digit, as in `af'`, opens none.
fn display_pieces(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    let mut previous = None;
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else {
            match quote {
                Some('"') if c == '\\' => escaped = true,
                Some(q) if q == c => quote = None,
                Some(_) => {}
                None if c == '"'
                    || (c == '\''
                        && !previous.is_some_and(|p: char| p.is_ascii_alphanumeric())) =>
                {
                    quote = Some(c);
                }
                None if c == ',' => {
                    pieces.push(&text[start..at]);
                    start = at + 1;
                }
                None => {}
            }
        }
        previous = Some(c);
    }
    pieces.push(&text[start..]);
    pieces
}

/// `text` split at the commas outside quotes.
fn split_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quote = None;
    let mut start = 0;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ',') => {
                parts.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

/// `text`, read as the operands of a `DB` line.
fn reparse(text: &str, profile: &Profile) -> Option<Vec<Operand>> {
    let directive = directive_of(&format!(" db {text}\n"), profile)?;
    Some(directive.operands().collect())
}

/// The expression `ABYTE`'s operand text starts with, and the text after
/// it. SjASMPlus reads as long an expression as it can, so `abyte 1 -1`
/// has the offset 0 and no bytes: the offset is the longest leading run,
/// ending before a space, that reads as one expression.
fn split_offset(text: &str, profile: &Profile) -> Option<(ast::Expr, String)> {
    let text = text.trim();
    // All of it one expression: an offset and no bytes.
    if one_expression(text, profile).is_some() {
        return None;
    }
    let spaces: Vec<usize> = text
        .char_indices()
        .filter(|(_, c)| *c == ' ' || *c == '\t')
        .map(|(at, _)| at)
        .collect();
    for at in spaces.into_iter().rev() {
        let (head, rest) = text.split_at(at);
        let rest = rest.trim_start();
        if rest.is_empty() || head.trim().is_empty() {
            continue;
        }
        if let Some(expr) = one_expression(head, profile) {
            return Some((expr, rest.to_owned()));
        }
    }
    None
}

/// `text` as one expression, if it reads as one and nothing more.
fn one_expression(text: &str, profile: &Profile) -> Option<ast::Expr> {
    let directive = directive_of(&format!(" dd {text}\n"), profile)?;
    let operands: Vec<Operand> = directive.operands().collect();
    match operands.as_slice() {
        [only] => only.expr(),
        _ => None,
    }
}

/// The directive `source`, one line, holds, with no problems.
fn directive_of(source: &str, profile: &Profile) -> Option<ast::Directive> {
    let parse = crate::parse(source, *profile).ok()?;
    if !parse.diagnostics().is_empty() {
        return None;
    }
    ast::SourceFile::cast(parse.tree().root())?
        .lines()
        .next()?
        .statement()
        .and_then(|statement| match statement {
            ast::Statement::Directive(directive) => Some(directive),
            _ => None,
        })
}
