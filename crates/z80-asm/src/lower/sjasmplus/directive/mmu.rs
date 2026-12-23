//! `MMU`, as SjASMPlus 1.24.0's `dirMMU` reads it. The assembler does the
//! mapping, which it is told of in [`Lowered::mapping`], since only it knows
//! which slot `PAGE` changes and where bytes are going.

use super::super::super::expr::Problem;
use super::super::super::{Lowered, Mapping, PastSlot, Warning};
use super::{Lowering, label_only};
use crate::expand::sjasmplus::devices::Device;

impl Lowering<'_> {
    /// `MMU first[ last| option],page[,address]`.
    pub(super) fn mmu(&self, label: Option<String>, device: &Device) -> Result<Lowered, Problem> {
        let text = self.raw_text();
        let pieces: Vec<&str> = text.split(',').map(str::trim).collect();
        let mut warned = Vec::new();
        let (slots, past) = match pieces[0].rsplit_once(char::is_whitespace) {
            Some((slot, option))
                if option.len() == 1 && option.as_bytes()[0].is_ascii_alphabetic() =>
            {
                let past = match option.to_ascii_lowercase().as_str() {
                    "e" => PastSlot::Error,
                    "w" => PastSlot::Warning,
                    "n" => PastSlot::NextPage,
                    _ => {
                        let from = text.find(slot).map_or(0, |at| at + slot.len());
                        let rest = text[from..].trim_start().to_owned();
                        warned.push(Warning::SlotOption(rest));
                        PastSlot::NextSlot
                    }
                };
                (slot.trim_end(), Some(past))
            }
            _ => (pieces[0], None),
        };
        if slots.is_empty() {
            return Err(self.problem("[MMU] First slot number parsing failed"));
        }
        let no_page = || self.problem("[MMU] Comma and page number expected after slot info");
        let (first, last) = match self.expression_text(slots) {
            Ok(slot) => {
                if pieces.len() == 1 {
                    return Err(match past {
                        Some(_) => no_page(),
                        None => self.problem("[MMU] Second slot number parsing failed"),
                    });
                }
                let slot = self.required(&slot)?;
                (slot, slot)
            }
            // The first value is as long as it can be, as SjASMPlus reads it.
            Err(problem) => {
                let (first, last) = slots
                    .rmatch_indices(char::is_whitespace)
                    .find_map(|(at, _)| {
                        let first = self.expression_text(slots[..at].trim_end()).ok()?;
                        let last = self.expression_text(slots[at..].trim_start()).ok()?;
                        Some((first, last))
                    })
                    .ok_or(problem)?;
                if past.is_some() || pieces.len() == 1 {
                    return Err(no_page());
                }
                (self.required(&first)?, self.required(&last)?)
            }
        };
        let value = |piece: &str, message: &str| match piece {
            "" => Err(self.problem(message)),
            piece => self.required(&self.expression_text(piece)?),
        };
        let page = value(pieces[1], "[MMU] Page number parsing failed")?;
        let address = match pieces.get(2) {
            Some(piece) => Some(value(piece, "[MMU] address parsing failed")?),
            None => None,
        };
        if let Some(extra) = pieces.get(3) {
            return Err(self.problem(format!("Unexpected: ,{extra}")));
        }
        let (first, last) = (device.slot(first), device.slot(last));
        if first < 0 || last < first || i64::from(device.slots) <= last {
            return Err(self.problem(format!(
                "[MMU] Slot number(s) must be in range 0..{} (or exact starting address of slot) \
                 and form a range",
                device.slots - 1
            )));
        }
        if page < 0 || i64::from(device.pages) <= page.saturating_add(last - first) {
            return Err(self.problem(format!(
                "[MMU] Requested page(s) must be in range 0..{}",
                device.pages - 1
            )));
        }
        let address = address.map(|value| {
            if !(-0x8000..=0xFFFF).contains(&value) {
                warned.push(Warning::Truncated { value, bits: 16 });
            }
            let address = value & 0xFFFF;
            let size = 0x1_0000 / i64::from(device.slots);
            let (start, end) = (first * size, (last + 1) * size - 1);
            if !(start..=end).contains(&address) {
                warned.push(Warning::SlotAddress {
                    address,
                    start,
                    end,
                });
            }
            address
        });
        Ok(Lowered {
            warned,
            mapping: Some(Mapping {
                first,
                last,
                page,
                past: past.unwrap_or_default(),
                address,
            }),
            ..label_only(label)
        })
    }
}
