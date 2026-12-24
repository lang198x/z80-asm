//! The `SAVENEX` commands that fill in a ZX Spectrum Next program, as
//! SjASMPlus 1.24.0 reads them. `OPEN`, `CORE`, `AUTO` and a plain `CLOSE`
//! are in [`save`](super::save).

use asm198x_ir::Expr as Ir;

use super::super::super::expr::Problem;
use super::super::super::{FileCommand, IncludedFile, Lowered, NexPalette, NexScreen, NexStep};
use super::super::super::{NexPixels, Warning};
use super::super::warnings::fix_slashes;
use super::{Lowering, label_only};
use crate::expand::sjasmplus::devices::Device;

type Binaries<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

/// `text` split after its first word. The word is empty unless it is all in
/// capitals or all in small letters, as SjASMPlus wants a command.
pub(super) fn command(text: &str) -> (String, &str) {
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let small = word.to_ascii_lowercase();
    let known = word == small || word == word.to_ascii_uppercase();
    (if known { small } else { String::new() }, rest.trim())
}

impl Lowering<'_> {
    /// A `SAVENEX` command, or `None` for one [`save_nex`](Self::save_nex)
    /// makes an operation of.
    pub(super) fn nex_step(
        &self,
        label: Option<&String>,
        device: Option<&Device>,
        binaries: &mut Binaries<'_>,
    ) -> Result<Option<Lowered>, Problem> {
        let text = self.raw_text();
        let (word, rest) = command(&text);
        let mut warned = Vec::new();
        let step = match word.as_str() {
            "cfg" => NexStep::Config(self.nex_values(
                rest,
                1..=4,
                "CFG <border 0..7>[,<fileHandle 0/1/$4000+>[,<PreserveNextRegs 0/1>\
                 [,<2MbRamReq 0/1>]]]",
            )?),
            "cfg3" => {
                let syntax = "CFG3 <DoCRC 0/1>[,<PreserveExpansionBus 0/1>\
                              [,<CLIbufferAdr>,<CLIbufferSize>]]";
                let values = self.nex_values(rest, 1..=4, syntax)?;
                if values.len() == 3 {
                    return Err(self.nex_syntax(syntax));
                }
                NexStep::Config3(values)
            }
            "bar" => NexStep::Bar(self.nex_values(
                rest,
                2..=5,
                "BAR <loadBar 0/1>,<barColour 0..255>[,<startDelay 0..255>\
                 [,<bankDelay 0..255>[,<posY 0..255>]]]",
            )?),
            "bank" => {
                let banks = rest.split(',').map(str::trim);
                NexStep::Banks(
                    banks
                        .map(|bank| match bank {
                            "" => Err(self.problem("[SAVENEX] expected bank number 0..111")),
                            bank => self.expression_text(bank),
                        })
                        .collect::<Result<_, _>>()?,
                )
            }
            "copper" => {
                NexStep::Copper(self.nex_place(rest, "COPPER <Page8kNum 0..223>,<offset>")?)
            }
            "palette" => NexStep::Palette(self.nex_palette(rest, binaries, &mut warned)?),
            "screen" => NexStep::Screen(self.nex_screen(rest, binaries, &mut warned)?),
            "close" if !rest.is_empty() => {
                NexStep::Close(self.nex_appended(rest, binaries, &mut warned)?)
            }
            _ => return Ok(None),
        };
        if device.is_none_or(|device| &*device.name != "ZXSPECTRUMNEXT") {
            return Err(self.problem("[SAVENEX] is allowed only in ZXSPECTRUMNEXT device mode"));
        }
        Ok(Some(Lowered {
            warned,
            file: Some(FileCommand::Nex(step)),
            ..label_only(label.cloned())
        }))
    }

    fn nex_syntax(&self, syntax: &str) -> Problem {
        self.problem(format!("[SAVENEX] expected syntax is {syntax}"))
    }

    /// The values in `text`, with commas between them.
    fn nex_values(
        &self,
        text: &str,
        count: std::ops::RangeInclusive<usize>,
        syntax: &str,
    ) -> Result<Vec<Ir>, Problem> {
        let pieces: Vec<&str> = text.split(',').map(str::trim).collect();
        if !count.contains(&pieces.len()) || pieces.contains(&"") {
            return Err(self.nex_syntax(syntax));
        }
        pieces
            .into_iter()
            .map(|piece| self.expression_text(piece))
            .collect()
    }

    /// `page,offset`.
    fn nex_place(&self, text: &str, syntax: &str) -> Result<[Ir; 2], Problem> {
        self.nex_values(text, 2..=2, syntax)?
            .try_into()
            .map_err(|_| self.nex_syntax(syntax))
    }

    /// The file `text` names, and what is after the name.
    fn nex_file(
        &self,
        text: &str,
        binaries: &mut Binaries<'_>,
        warned: &mut Vec<Warning>,
        what: &str,
    ) -> Result<(IncludedFile, String), Problem> {
        // A name with no quotes ends at a blank, and so may hold a comma.
        let (name, rest) = self.delimited_name(text)?;
        let name = fix_slashes(name, true, warned);
        let data = (!name.is_empty()).then(|| binaries(&name)).flatten();
        let data = data.ok_or_else(|| Problem {
            range: self.name_range(),
            ..self.problem(format!("[SAVENEX] Error opening {what}: {name}"))
        })?;
        Ok((IncludedFile { name, data }, rest))
    }

    fn nex_palette(
        &self,
        text: &str,
        binaries: &mut Binaries<'_>,
        warned: &mut Vec<Warning>,
    ) -> Result<NexPalette, Problem> {
        let (kind, rest) = command(text);
        Ok(match kind.as_str() {
            "none" if rest.is_empty() => NexPalette::None,
            "default" if rest.is_empty() => NexPalette::Default,
            "none" | "default" => return Err(self.problem(format!("Unexpected: {rest}"))),
            "mem" => {
                let syntax = "MEM <palPage8kNum 0..223>,<palOffset 0+>";
                NexPalette::Memory(self.nex_place(rest, syntax)?)
            }
            "bmp" => {
                let syntax = "BMP <filename>";
                if rest.is_empty() {
                    return Err(self.nex_syntax(syntax));
                }
                let (picture, rest) = self.nex_file(rest, binaries, warned, "file")?;
                if !rest.is_empty() {
                    return Err(self.nex_syntax(syntax));
                }
                NexPalette::Bmp(picture)
            }
            _ => {
                return Err(self.problem(format!(
                    "[SAVENEX] unknown palette command (commands: NONE, DEFAULT, MEM, BMP): {text}"
                )));
            }
        })
    }

    fn nex_screen(
        &self,
        text: &str,
        binaries: &mut Binaries<'_>,
        warned: &mut Vec<Warning>,
    ) -> Result<NexScreen, Problem> {
        let (kind, rest) = command(text);
        let pixels = match kind.as_str() {
            "l2" => NexPixels::Layer2,
            "l2_320" => NexPixels::Layer2x320,
            "l2_640" => NexPixels::Layer2x640,
            "lr" => NexPixels::LoRes,
            "scr" | "shc" if !rest.is_empty() => {
                return Err(self.problem(format!("Unexpected: {rest}")));
            }
            "scr" => return Ok(NexScreen::Ula),
            "shc" => return Ok(NexScreen::HiColour),
            "shr" if rest.is_empty() => return Ok(NexScreen::HiRes(None)),
            "shr" => return Ok(NexScreen::HiRes(Some(self.expression_text(rest)?))),
            "tile" => {
                let syntax = "TILE <NextReg $6B>,<NextReg $6C>,<NextReg $6E>,<NextReg $6F>\
                              [,<AlsoStoreBank5 0/1 = 1>]";
                let mut values = self.nex_values(rest, 4..=5, syntax)?;
                let store = values.get(4).cloned();
                values.truncate(4);
                let registers = values.try_into().map_err(|_| self.nex_syntax(syntax))?;
                return Ok(NexScreen::Tilemap { registers, store });
            }
            "bmp" => return self.nex_picture(rest, binaries, warned),
            _ => {
                return Err(self.problem(format!(
                    "[SAVENEX] unknown screen type (types: BMP, L2, L2_320, L2_640, LR, SCR, \
                     SHC, SHR, TILE): {text}"
                )));
            }
        };
        let syntax = "... [<Page8kNum 0..223>,<offset>[,<palPage8kNum 0..223>,<palOffset>]]";
        let values = if rest.is_empty() {
            Vec::new()
        } else {
            self.nex_values(rest, 2..=4, syntax)?
        };
        let mut values = values.into_iter();
        let mut place = || match (values.next(), values.next()) {
            (None, _) => Ok(None),
            (Some(page), Some(offset)) => Ok(Some([page, offset])),
            (Some(_), None) => Err(self.nex_syntax(syntax)),
        };
        Ok(NexScreen::Memory {
            pixels,
            data: place()?,
            palette: place()?,
        })
    }

    /// `BMP "file"[,savePalette[,paletteOffset]]`.
    fn nex_picture(
        &self,
        text: &str,
        binaries: &mut Binaries<'_>,
        warned: &mut Vec<Warning>,
    ) -> Result<NexScreen, Problem> {
        let (picture, rest) = self.nex_file(text, binaries, warned, "file")?;
        let syntax = "BMP <filename>[,<savePalette 0/1>[,<paletteOffset 0..15>]]";
        let values = match rest.strip_prefix(',') {
            Some(rest) => self.nex_values(rest, 1..=2, syntax)?,
            None if rest.is_empty() => Vec::new(),
            None => return Err(self.problem(format!("Unexpected: {rest}"))),
        };
        let mut values = values.into_iter();
        Ok(NexScreen::Bmp {
            picture,
            save_palette: values.next(),
            palette_offset: values.next(),
        })
    }

    /// The files `CLOSE` adds, with commas between them.
    fn nex_appended(
        &self,
        text: &str,
        binaries: &mut Binaries<'_>,
        warned: &mut Vec<Warning>,
    ) -> Result<Vec<IncludedFile>, Problem> {
        let mut files = Vec::new();
        let mut left = text.to_owned();
        while !left.is_empty() {
            let (file, rest) = self.nex_file(&left, binaries, warned, "append file")?;
            files.push(file);
            left = match rest.strip_prefix(',') {
                Some(rest) => rest.trim_start().to_owned(),
                None if rest.is_empty() => rest,
                None => return Err(self.problem(format!("Unexpected: {rest}"))),
            };
        }
        Ok(files)
    }
}
