//! The warnings a profile's tool gives, measured on it, which the runner
//! and lowering both give.

/// A warning the profile's tool gives for a line, about how it read the
/// source rather than what it assembled. Each was measured on the tool.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Warning {
    /// An empty string literal, which SjASMPlus warns of, as data or a
    /// value: `db "",1`. The text is the line's code from the literal on,
    /// as SjASMPlus prints it.
    EmptyString(String),
    /// An empty string literal read as a value, which SjASMPlus reads as 0
    /// and warns of beside [`EmptyString`](Self::EmptyString): `dw ""`. The
    /// text is the line's code from the literal on.
    EmptyStringValue(String),
    /// A string literal read as a value with more than four bytes, of which
    /// SjASMPlus keeps the last four: `x equ "abcde"` is `$62636465`.
    TruncatedString {
        /// The value kept, as an unsigned 32-bit number.
        value: u32,
        /// The literal, quotes included.
        literal: String,
    },
    /// An escape SjASMPlus does not know, kept with its backslash:
    /// `db "\q"` is `\` and `q`. The text is the line's code from the
    /// backslash on.
    UnknownEscape(String),
    /// More bytes after a `BLOCK` count than it counts, of which SjASMPlus
    /// keeps that many: `block 2,1,2,3` is `1,2`. The number is the count.
    ShortBlock(usize),
    /// A negative `BLOCK` count, which moves SjASMPlus's address back.
    NegativeBlock,
    /// Bytes after a negative `BLOCK` count, which SjASMPlus drops. The
    /// number is the count.
    NegativeBlockFill(i64),
    /// A value too wide for where it goes, of which SjASMPlus keeps the low
    /// bits: `bit 256,e` is `bit 0,e`.
    Truncated {
        /// The value as written, before it was cut down.
        value: i64,
        /// How many bits it was cut to: 8, 16 or 24.
        bits: u8,
    },
    /// A fake instruction, under SjASMPlus's `OPT --syntax=f`: `ld bc,de`.
    /// The text is the instruction as written.
    Fake(String),
    /// SjASMPlus's `SLOT` or `PAGE` with no `DEVICE`, which does nothing.
    /// The text is the directive's name.
    DeviceOnly(String),
    /// An `INCBIN` that asks for no bytes.
    NoData,
    /// `out (c),0`, which a CMOS Z80 runs as `out (c),255`.
    Out0,
    /// A SjASMPlus `IF`, `IFN`, `ELSEIF` or `WHILE` condition using a label
    /// with no value yet in this pass. SjASMPlus gives it before its last
    /// pass only: see [`is_early`](Self::is_early). The text is the line as
    /// SjASMPlus quotes it for that directive.
    ForwardReference(String),
    /// A SjASMPlus `ORG` that moves the address once bytes have gone to the
    /// output file, which it does not pad: `[fileorg]`. The number is how
    /// far it moves, which may be negative. An assembler gives it, where it
    /// writes bytes as SjASMPlus's `--raw` does.
    FileOrg(i64),
    /// A SjASMPlus `ORG` in a `DISP` block, which moves the block's address
    /// and not where its bytes go: `[displacedorg]`. An assembler gives it,
    /// after any [`FileOrg`](Self::FileOrg).
    DisplacedOrg,
    /// A value in a relocated block that moves, but not as an address does:
    /// `[reldiverts]`. An assembler gives it.
    RelocationDiverts,
    /// A value in a relocated block that moves where the machine code cannot
    /// be corrected, such as in one byte: `[relunstable]`. An assembler gives
    /// it.
    RelocationUnstable,
    /// An `ALIGN` with a value in a relocated block: `[relalign]`.
    RelocatedAlign,
    /// A 48K `SAVESNA` that has to put its start address over the first two
    /// bytes of the screen, as the program used the stack SjASMPlus sets
    /// up: `[sna48]`. An assembler gives it, since it has the memory.
    SnapshotOverwrites,
    /// A `SAVESNA` for a device with more than 128K, of which the snapshot
    /// holds 128K: `[sna128]`. The text is the file. An assembler gives it.
    SnapshotPartial(String),
    /// A `SAVESNA` with a start address when `END` gives one too. An
    /// assembler gives it.
    SnapshotStart,
    /// The same for a `SAVECPCSNA`.
    CpcSnapshotStart,
    /// An `EMPTYTRD` label of more than 8 characters. The text is the 8 kept.
    TrDosLabel(String),
    /// A `SAVETRD` name whose extension is not one TR-DOS uses: `[trdext]`.
    /// The text is the name.
    TrDosExtension(String),
    /// A `SAVETRD` name with an extension of more than one letter:
    /// `[trdext3]`. The text is the name.
    TrDosLongExtension(String),
    /// The same for one that starts with `B`, of which that is all TR-DOS
    /// keeps: `[trdextb]`. The text is the name.
    TrDosBasicExtension(String),
    /// A `SAVETRD` of a name the disk already has: `[trddup]`. The text is
    /// the disk. An assembler gives it.
    TrDosDuplicate(String),
    /// A `SAVETRD` line to start at that is past 9999, or for a file that
    /// isn't BASIC, which is dropped. An assembler gives it.
    TrDosAutostart,
    /// A `SAVETAP` of the whole machine whose system variables differ from
    /// those SjASMPlus compares them with. An assembler gives it.
    TapeLeavesOut,
    /// A `BPLIST` format SjASMPlus doesn't know, read as Unreal's. The text
    /// is what was written.
    BreakpointFormat(String),
    /// The first `EXPORT` of a program, which names the export file, given
    /// here. An assembler gives it, in the first pass.
    ExportFile(String),
    /// A `SETBREAKPOINT` in a program with no `BPLIST`: `[bpfile]`. An
    /// assembler gives it.
    NoBreakpointFile,
    /// A `SAVEDEV` of 0 bytes, which writes no file.
    SavesNothing,
    /// A SjASMPlus `ORG address,page` whose page goes in a slot that does
    /// not hold the address: `[orgpage]`. An assembler gives it.
    OrgPage {
        /// The address.
        address: i64,
        /// The slot `PAGE` changes.
        slot: usize,
        /// The slot's first address.
        start: i64,
        /// Its last.
        end: i64,
    },
    /// A SjASMPlus `MMU` option that is none of `e`, `w` and `n`, and is
    /// ignored. The text is the line's from there on.
    SlotOption(String),
    /// A SjASMPlus `MMU` address outside the slots it maps.
    SlotAddress {
        /// The address.
        address: i64,
        /// The slots' first address.
        start: i64,
        /// Their last.
        end: i64,
    },
    /// A SjASMPlus `DISP` in a `DISP` block, which does nothing.
    DisplacedTwice,
    /// A SjASMPlus label or `EQU` whose value in the last pass differs from
    /// the pass before. An assembler gives it.
    LabelChanged {
        /// The value in the pass before.
        previous: i64,
        /// The value now.
        now: i64,
    },
    /// A SjASMPlus `DG` line writing its 1s with more than one character.
    /// SjASMPlus gives it once an assembly: see
    /// [`is_once`](Self::is_once).
    DgOnes,
    /// A SjASMPlus `DG` line writing a 1 as `0`. SjASMPlus gives it once an
    /// assembly.
    DgZero,
    /// A SjASMPlus macro or included file that ends with `SLDOPT swapon`
    /// and `swapoff` unpaired: `[sldswap]`. The text is its name.
    SldSwap(String),
    /// A SjASMPlus `DEVICE` given a RAMTOP for a device that keeps none:
    /// the Next, `NOSLOT64K` and the Amstrads. `[noramtop]`.
    NoRamtop,
    /// A SjASMPlus `DEVICE` reopening a device with a RAMTOP other than the
    /// one it was made with. `[devramtop]`.
    DevRamtop,
    /// An empty SjASMPlus macro argument or `DEFARRAY` item, as in `mm 1,`.
    /// The text is the line from where the argument starts.
    EmptyArgument(String),
    /// SjASMPlus's `OPT pop` with no syntax pushed before it.
    OptPopEmpty,
    /// SjASMPlus's `OPT reset push`: a push after a reset on the same line.
    OptPushAfterReset,
    /// SjASMPlus's `UNDEFINE name` for a name no `DEFINE` made. The text is
    /// the name.
    UndefineNotFound(String),
    /// SjASMPlus's `ENDM` ending a `DUP`, `REPT` or `WHILE` body.
    EndmEndsRepeat,
    /// A SjASMPlus module still open when the source ends. The text is its
    /// full name.
    EndmoduleMissing(String),
    /// SjASMPlus's `?name`, which it reads as `name` and warns will go. The
    /// text is the line's code from the `?` on.
    QuestionName(String),
    /// A number with a decimal part that is not zero, which SjASMPlus
    /// throws away: `1.5` is 1. The text is the line's code from the
    /// number on.
    DecimalPart(String),
    /// A number whose decimal part is zero: `1.0`. SjASMPlus gives it only
    /// where [`WarningSwitches`] turn it on. The text is the line's code
    /// from the number on.
    ZeroDecimalPart(String),
    /// An `LD` that reads memory at an address below 256, as `ld a,(5)`
    /// does. SjASMPlus gives it only where [`WarningSwitches`] turn it on.
    /// The number is the address.
    LowMemory(u8),
    /// A `SAVENEX` stack over bytes that are not zero: `[nexstack]`. An
    /// assembler gives it, since it has the memory.
    NexStack,
    /// SjASMPlus's `OPT -Wname` for a name that is no warning's. The text is
    /// the name.
    UnknownSwitch(String),
    /// A SjASMPlus label named as one of its operator words, such as
    /// `low` or `XOR`. The text is the label's full name.
    OpKeyword(String),
    /// A `\` in a file name, which SjASMPlus turns into `/`. The text is
    /// the name as written.
    Backslash(String),
    /// A labelled instance of a SjASMPlus structure whose definition used
    /// `ALIGN`, at an address that alignment does not divide.
    Misaligned {
        /// The structure's full name.
        name: String,
        /// The largest `ALIGN` its definition used.
        align: i64,
        /// How many bytes short of the next aligned address it is.
        by: i64,
    },
    /// A SjASMPlus structure instance at a designed address, `s = $8000`,
    /// with no label, which makes nothing.
    DesignedWithoutLabel,
    /// A SjASMPlus `LUA` block run in one pass only, `PASS1`, `PASS2` or
    /// `PASS3`, that wrote machine code. SjASMPlus warns at its `ENDLUA`
    /// line; `luamc-ok` on the `LUA` or `ENDLUA` line silences it. The
    /// host gives it, as only the host knows what the block wrote.
    LuaMachineCode,
}

impl Warning {
    /// Whether SjASMPlus gives the warning only before its last pass, as
    /// its `W_EARLY` warnings, so an assembler records it from the passes
    /// before the last rather than from the last.
    #[must_use]
    pub const fn is_early(&self) -> bool {
        matches!(self, Self::ForwardReference(_))
    }

    /// Whether SjASMPlus gives the warning at most once an assembly, so an
    /// assembler keeps only the first of a kind.
    #[must_use]
    pub const fn is_once(&self) -> bool {
        matches!(self, Self::DgOnes | Self::DgZero)
    }

    /// SjASMPlus's name for the warning, which it prints in brackets and
    /// which `-ok` after it in the line's comment silences, as in
    /// `out (c),0 ; out0-ok`; `None` for a warning it gives no name.
    #[must_use]
    pub fn id(&self) -> Option<&'static str> {
        match self {
            Self::EmptyString(_) => Some("emptystr"),
            Self::ShortBlock(_) | Self::NegativeBlockFill(_) => Some("shortblock"),
            Self::Fake(_) => Some("fake"),
            Self::Out0 => Some("out0"),
            Self::DecimalPart(_) => Some("decimaln"),
            Self::ZeroDecimalPart(_) => Some("decimalz"),
            Self::LowMemory(_) => Some("rdlow"),
            Self::NexStack => Some("nexstack"),
            Self::ForwardReference(_) => Some("fwdref"),
            Self::FileOrg(_) => Some("fileorg"),
            Self::DisplacedOrg => Some("displacedorg"),
            Self::RelocationDiverts => Some("reldiverts"),
            Self::RelocationUnstable => Some("relunstable"),
            Self::RelocatedAlign => Some("relalign"),
            Self::NoBreakpointFile => Some("bpfile"),
            Self::SnapshotOverwrites => Some("sna48"),
            Self::SnapshotPartial(_) => Some("sna128"),
            Self::TrDosExtension(_) => Some("trdext"),
            Self::TrDosLongExtension(_) => Some("trdext3"),
            Self::TrDosBasicExtension(_) => Some("trdextb"),
            Self::TrDosDuplicate(_) => Some("trddup"),
            Self::OrgPage { .. } => Some("orgpage"),
            Self::SldSwap(_) => Some("sldswap"),
            Self::NoRamtop => Some("noramtop"),
            Self::DevRamtop => Some("devramtop"),
            Self::OpKeyword(_) => Some("opkeyword"),
            Self::Backslash(_) => Some("backslash"),
            Self::LuaMachineCode => Some("luamc"),
            _ => None,
        }
    }

    /// The warning as the tool words it, without its location.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::EmptyString(rest) => format!("empty string: {rest}"),
            Self::EmptyStringValue(rest) => {
                format!("Empty string literal converted to value 0!: {rest}")
            }
            Self::TruncatedString { value, literal } => {
                format!("String literal truncated to 0x{value:X}: {literal}")
            }
            Self::UnknownEscape(rest) => format!("Unknown escape: {rest}"),
            Self::ShortBlock(count) => format!("init data for block truncated to length: {count}"),
            Self::NegativeBlock => "Negative BLOCK moves PC backwards".to_owned(),
            Self::NegativeBlockFill(count) => {
                format!("init data for block truncated to length: {count}")
            }
            // SjASMPlus prints both as 32-bit numbers.
            Self::Truncated { value, bits } => {
                let mask = (1u64 << bits) - 1;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let whole = *value as u32;
                let kept = u64::from(whole) & mask;
                let digits = usize::from(*bits / 4);
                format!("value 0x{whole:X} is truncated to {bits}bit value: 0x{kept:0digits$X}")
            }
            Self::Fake(instruction) => format!("Fake instruction: {instruction}"),
            Self::DeviceOnly(word) if word == "MMU" => {
                "MMU is allowed only in real device emulation mode (See DEVICE)".to_owned()
            }
            Self::DeviceOnly(word) => {
                format!("{word} only allowed in real device emulation mode (See DEVICE)")
            }
            Self::NoData => "include data: requested to include no data (length=0)".to_owned(),
            Self::Out0 => {
                "'out (c),0' is unstable, on CMOS based chips it does `out (c),255`".to_owned()
            }
            Self::ForwardReference(rest) => format!("forward reference of symbol: {rest}")
                .trim_end()
                .to_owned(),
            Self::FileOrg(by) => {
                format!("ORG does not pad output file to reach target address, bytes skipped: {by}")
            }
            Self::DisplacedOrg => "ORG-address set inside displaced block, the physical address \
                                   is not modified, only displacement address"
                .to_owned(),
            Self::RelocationDiverts => "Expression can't be relocated by simple \"+offset\" \
                                        mechanics, value diverts differently."
                .to_owned(),
            Self::RelocationUnstable => "Relocation makes one of the expressions unstable, \
                                         resulting machine code is not relocatable"
                .to_owned(),
            Self::RelocatedAlign => "[ALIGN] inside relocation block: may become misaligned when \
                                     relocated"
                .to_owned(),
            Self::SnapshotOverwrites => "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to \
                                         48k snapshot imperfect format."
                .to_owned(),
            Self::SnapshotPartial(file) => {
                format!("only 128kb will be written to snapshot: {file}")
            }
            Self::TrDosLabel(label) => {
                format!("[EMPTYTRD] label will be truncated to 8 characters: {label}")
            }
            Self::TrDosExtension(name) => format!(
                "invalid file extension, TRDOS official extensions are B, C, D and #.: {name}"
            ),
            Self::TrDosLongExtension(name) => {
                format!("3-letter extension of TRDOS file (unofficial extension): {name}")
            }
            Self::TrDosBasicExtension(name) => {
                format!("the \"B\" extension is always single letter: {name}")
            }
            Self::TrDosDuplicate(disk) => {
                format!("TRD file already exists, creating one more!: {disk}")
            }
            Self::TrDosAutostart => "zx.trdimage_add_file: autostart value is BASIC program line \
                                     number (0..9999) (in lua use -1 otherwise)."
                .to_owned(),
            Self::TapeLeavesOut => {
                "[SAVETAP] Tape file will not contain data from 0x5B00 to 0x5E00".to_owned()
            }
            Self::BreakpointFormat(text) => format!(
                "[BPLIST] invalid breakpoints file type (valid: \"unreal\", \"zesarux\", \"mame\", \
                 \"fuse\"): {text}"
            ),
            Self::ExportFile(name) => format!(
                "[EXPORT] Filename for exportfile was not indicated. Output will be in: {name}"
            ),
            Self::NoBreakpointFile => "breakpoints file was not specified".to_owned(),
            Self::SavesNothing => "[SAVEDEV] zero length requested".to_owned(),
            Self::CpcSnapshotStart => "[SAVECPCSNA] Start address was also defined by END, \
                                       SAVECPCSNA argument used instead"
                .to_owned(),
            Self::SnapshotStart => "[SAVESNA] Start address was also defined by END, SAVESNA \
                                    argument used instead"
                .to_owned(),
            Self::OrgPage {
                address,
                slot,
                start,
                end,
            } => format!(
                "[ORG] page argument affects current slot while address is outside: address \
                 0x{address:04X} vs slot {slot} range 0x{start:04X}..0x{end:04X}"
            ),
            Self::SlotOption(rest) => {
                format!("[MMU] Unknown slot option (legal: e, w, n): {rest}")
            }
            Self::SlotAddress {
                address,
                start,
                end,
            } => format!(
                "[MMU] Requested ORG address 0x{address:04X} is out of range \
                 0x{start:04X}..0x{end:04X}"
            ),
            Self::DisplacedTwice => {
                "[DISP] displacement inside another displacement block, ignoring it.".to_owned()
            }
            // SjASMPlus prints both as unsigned 32-bit numbers.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Self::LabelChanged { previous, now } => format!(
                "Label has different value in pass 3: previous value {} not equal {}",
                *previous as u32, *now as u32
            ),
            Self::DgOnes => "[DG] multiple characters used for 'ones'".to_owned(),
            Self::DgZero => "[DG] character '0' in DG works as value 1".to_owned(),
            Self::SldSwap(name) => {
                format!("SLDOPT swapon/swapoff unevenly paired within macro/include: {name}")
            }
            Self::NoRamtop => {
                "current device doesn't init memory in any way (RAMTOP is ignored)".to_owned()
            }
            Self::DevRamtop => {
                "[DEVICE] this device was already opened with different RAMTOP value".to_owned()
            }
            Self::EmptyArgument(rest) => format!("[Macro argument parser] empty value: {rest}")
                .trim_end()
                .to_owned(),
            Self::OptPopEmpty => "[OPT] no previous syntax found".to_owned(),
            Self::OptPushAfterReset => "[OPT] pushing syntax status after reset".to_owned(),
            Self::UndefineNotFound(name) => format!("[UNDEFINE] Identifier not found: {name}"),
            Self::EndmEndsRepeat => "ENDM used as DUP/REPT block terminator, this is deprecated \
                                     (and bugged when used inside macro), change to EDUP or ENDR"
                .to_owned(),
            Self::EndmoduleMissing(name) => format!("ENDMODULE missing for module: {name}"),
            Self::QuestionName(rest) => {
                format!("?<symbol> operator is deprecated and will be removed in v2.x: {rest}")
            }
            Self::DecimalPart(rest) | Self::ZeroDecimalPart(rest) => {
                format!("decimal part is ignored: {rest}")
            }
            Self::LowMemory(address) => {
                format!("Reading memory at low address: {address}")
            }
            Self::NexStack => "[SAVENEX] non-zero data are in stackAddress area, may get \
                               overwritten by NEXLOAD"
                .to_owned(),
            Self::UnknownSwitch(name) => format!("unknown warning id in -W option: {name}")
                .trim_end()
                .to_owned(),
            Self::Misaligned { name, align, by } => format!(
                "Struct {name} did use ALIGN {align} in definition, but here it is misaligned by \
                 {by} bytes"
            ),
            Self::DesignedWithoutLabel => {
                "[STRUCT] designed address without label = no effect".to_owned()
            }
            Self::OpKeyword(name) => format!(
                "Label collides with one of the operator keywords, try capitalizing it or other \
                 name: {name}"
            ),
            Self::Backslash(name) => format!(
                "File name contains \\, use / instead (\\ fails on most of the supported \
                 platforms): {name}"
            ),
            Self::LuaMachineCode => {
                "When lua script emits machine code bytes, use \"ALLPASS\" modifier".to_owned()
            }
        }
    }
}

/// The names SjASMPlus's `-W` switches, in its order, but for `fake`, which
/// is a syntax option, and `all`.
const SWITCHED: [&str; 29] = [
    "noramtop",
    "devramtop",
    "fileorg",
    "displacedorg",
    "orgpage",
    "fwdref",
    "luamc",
    "nexstack",
    "sna48",
    "sna128",
    "trdext",
    "trdext3",
    "trdextb",
    "trddup",
    "relalign",
    "rdlow",
    "reldiverts",
    "relunstable",
    "dispmempage",
    "bpfile",
    "sldswap",
    "out0",
    "backslash",
    "opkeyword",
    "behost",
    "decimalz",
    "decimaln",
    "shortblock",
    "emptystr",
];

/// Which of SjASMPlus's named warnings are given, as `OPT -W` leaves them:
/// all but `rdlow` and `decimalz` at first. They hold for the whole
/// program, whatever `OPT push`, `pop` and `reset` do, and each pass starts
/// with what the last one left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarningSwitches(u32);

impl Default for WarningSwitches {
    fn default() -> Self {
        let mut switches = Self::every(true);
        switches.set("rdlow", false);
        switches.set("decimalz", false);
        switches
    }
}

impl WarningSwitches {
    /// Every switch `on`, as `-Wall` and `-Wno-all` leave them.
    pub(crate) const fn every(on: bool) -> Self {
        Self(if on { u32::MAX } else { 0 })
    }

    /// Turns the warning called `name` on or off; false if there is none.
    pub(crate) fn set(&mut self, name: &str, on: bool) -> bool {
        let Some(bit) = SWITCHED.iter().position(|known| *known == name) else {
            return false;
        };
        if on {
            self.0 |= 1 << bit;
        } else {
            self.0 &= !(1 << bit);
        }
        true
    }

    /// Whether these switches or `comment` silence `warning`. As SjASMPlus's
    /// `suppressedById` reads it, a comment does with the warning's name
    /// then `-ok` anywhere in it, in that case: `; out0-ok`. For `fake`, the
    /// name alone is enough.
    pub(crate) fn silence(self, warning: &Warning, comment: &str) -> bool {
        let Some(id) = warning.id() else {
            return false;
        };
        if id == "fake" {
            return comment.contains(id);
        }
        let off = SWITCHED
            .iter()
            .position(|known| *known == id)
            .is_some_and(|bit| self.0 & (1 << bit) == 0);
        off || comment.contains(&format!("{id}-ok"))
    }
}
