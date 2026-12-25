//! One line, as the expander hands it over, lowered to IR statements.

use asm198x_ir::{Expr as Ir, Operation};
use lang198x_syntax::{Diagnostic, TextRange};

use super::expr::{self, Known, Place, Problem, TrDosLookup};
use super::{Cpu, Quirk, directive, instruction};
use crate::ast::{self, Statement, View};
use crate::expand::ActiveLine;
use crate::expand::sjasmplus::structure::Use;
use crate::expand::sjasmplus::{Moved, Naming, names};
use crate::kinds;
use crate::profile::Profile;
pub use crate::warning::Warning;

/// A statement a line lowers to: a label, an operation, or both.
///
/// The label is the name the line defines. With [`Operation::Equ`] or
/// [`Operation::Set`] it takes that value, and otherwise the address of the
/// operation.
#[derive(Clone)]
#[non_exhaustive]
pub struct Item {
    /// The name defined, if any.
    pub label: Option<String>,
    /// What the statement does, if anything.
    pub op: Option<Operation>,
}

/// A lowered line: its statements, in order, and what PasmoNext did with it
/// that another assembler might not.
#[derive(Clone)]
#[non_exhaustive]
pub struct Lowered {
    /// The statements. Most lines make one. A label before `ORG` makes a
    /// second, since it takes the new address.
    pub items: Vec<Item>,
    /// The quirks lowering applied, for a tool that ports the source.
    pub quirks: Vec<Quirk>,
    /// The change the line makes to the scopes names live in, made after
    /// its statements.
    pub scope: Option<Scope>,
    /// A name the line defines that only the assembler can give a value, or
    /// a value it sets for later lines: a structure or one of its fields, or
    /// a name `RB` or `RW` reserves.
    pub definition: Option<Definition>,
    /// What the line asks the assembler to tell whoever runs it.
    pub message: Option<Message>,
    /// The warnings the tool gives for the line that no quirk explains.
    pub warned: Vec<Warning>,
    /// The page a SjASMPlus `DISP address,page` says its block is in. It
    /// goes with the [`PseudoPc`](Operation::PseudoPc) the line makes, and
    /// lasts until the block ends.
    pub displaced_page: Option<i64>,
    /// The page a SjASMPlus `EQU value,page` gives its label.
    pub label_page: Option<i64>,
    /// How far past its address, or the value it is given, a SjASMPlus label
    /// is: 1 for `label+1`, or for `label+*` before an instruction with its
    /// value there.
    pub label_offset: i64,
    /// What a SjASMPlus `OUTPUT` line, or one like it, does with the file
    /// assembled bytes go to. It takes effect after the line's label.
    pub file: Option<FileCommand>,
    /// The pages a SjASMPlus `MMU` line maps, after the line's label.
    pub mapping: Option<Mapping>,
    /// What a SjASMPlus `RELOCATE_START`, `RELOCATE_END` or
    /// `RELOCATE_TABLE` line does, after the line's label.
    pub relocation: Option<Relocation>,
    /// Values SjASMPlus uses as it reads the line, such as `ABYTE`'s offset.
    /// One that moves with a relocated block gets
    /// [`Warning::RelocationUnstable`].
    pub fixed: Vec<Ir>,
    /// The address a SjASMPlus `DISP` gives, as written. It must not move
    /// with a relocated block.
    pub displaces: Option<Ir>,
    /// The statements, by number, that hold a structure member's default
    /// and how it moved with the block the structure was defined in.
    pub moving: Vec<(usize, Moved)>,
    /// The statements, by number, after which the address goes back to 16
    /// bits, `$10000` to 0: a SjASMPlus block with no bytes left to fill, as
    /// in `ds 0` or `ds 1,5`.
    pub wraps: Vec<usize>,
}

/// What a SjASMPlus relocation directive does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Relocation {
    /// `RELOCATE_START`: from here on, labels move with the block.
    Start {
        /// Whether only the high byte of an address moves: `HIGH`.
        high: bool,
    },
    /// `RELOCATE_END`.
    End,
    /// `RELOCATE_TABLE`: the addresses to change, in the empty
    /// [`Words`](Operation::Words) the line lowers to.
    Table {
        /// What to take from each.
        subtract: i64,
    },
}

/// A label as SjASMPlus's `SIZEOF` sees it.
///
/// A label's count goes on until another at its level: a main label's until
/// the next main label, a local one's until the next of either. A label
/// further in, by [`SizeMark`](crate::expand::sjasmplus::SizeMark), stops no
/// count outside. An `ORG` outside a `DISP` block stops every count.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LabelSize {
    /// The label.
    pub name: String,
    /// Whether it is a local label.
    pub local: bool,
    /// What its size is.
    pub size: Size,
}

/// What `SIZEOF` gives for a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Size {
    /// The bytes counted from it.
    Counted,
    /// 0, with a warning: an `EQU`, `DEFL` or `=`. It stops a count as
    /// another label does.
    None,
    /// This many: a structure, or an instance of one. It stops no count.
    Fixed(i64),
}

/// Pages mapped into a device's slots by `MMU`: `page` into the first slot,
/// and the pages after it into the slots after that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mapping {
    /// The first slot. Each is a number in the device's range.
    pub first: i64,
    /// The last slot, which may be the first.
    pub last: i64,
    /// The page in the first slot.
    pub page: i64,
    /// What happens to bytes that run past the end of one of these slots.
    pub past: PastSlot,
    /// The address the next line is at, or `None` to leave it where it is.
    /// In a `DISP` block it is the block's address, as with `ORG`.
    pub address: Option<i64>,
}

/// What happens to bytes that run past the end of a slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PastSlot {
    /// They go on into the next slot.
    #[default]
    NextSlot,
    /// The program is refused: `e`.
    Error,
    /// They go on into the next slot, with a warning: `w`.
    Warning,
    /// The next page is mapped into the slot and the address goes back to
    /// its start: `n`. This happens as the slot is filled, before any more
    /// bytes.
    NextPage,
}

/// What a line does with the files SjASMPlus writes bytes to as it
/// assembles them. Each byte goes to the open output file and the open tape
/// block, whatever its address; an `ORG` writes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileCommand {
    /// `OUTPUT`: closes the open file and opens this one.
    Open {
        /// The file, or `None` for the one named last. If none was, that is
        /// the root source's name with `.out`.
        name: Option<String>,
        /// What happens to a file that exists.
        mode: OpenMode,
    },
    /// `OUTEND`: closes the open file, if there is one.
    Close,
    /// `SIZE`: how long the open file, or the next, is to be. It is filled
    /// with zeros when it closes, and longer than this is an error. -1 is
    /// no size.
    Size(Ir),
    /// `FPOS`: where in the open file the next byte goes.
    Seek {
        /// The place, or how far to move.
        to: Ir,
        /// Whether `to` counts from the place now, not the file's start.
        relative: bool,
    },
    /// `TAPOUT`: starts a tape block at the end of a file that exists.
    OpenTape {
        /// The file.
        name: String,
        /// The block's flag byte.
        flag: Ir,
    },
    /// `TAPEND`: ends the open tape block, if there is one.
    CloseTape,
    /// `HEXOUT`: starts an Intel HEX file. Each byte assembled from here on
    /// goes in it at the address it is assembled for. It is an error if one
    /// is open.
    OpenHex {
        /// The file.
        name: String,
    },
    /// `HEXEND`: ends the open Intel HEX file, which is an error if there is
    /// none. The end of the program ends it too, with the address `END`
    /// gives, or with no start record if `END` gives none.
    CloseHex {
        /// Where the program starts running, 0 to $FFFF, or -1 for no start
        /// record. `None` is 0, whatever `END` gives.
        start: Option<Ir>,
    },
    /// `EXPORT`: lists a label's value in the export file, as
    /// `name: EQU 0x0000002A`. The file is named after the source file that
    /// holds the first `EXPORT`, with `.exp` for its extension, and that line
    /// gives [`Warning::ExportFile`].
    ///
    /// [`Warning::ExportFile`]: super::Warning::ExportFile
    Export {
        /// The label, as the line writes it.
        name: String,
        /// Its value, which is 0 before the last pass.
        value: Ir,
    },
    /// `SAVESNA`: writes the device's memory as a ZX Spectrum snapshot, as
    /// it stands at this line.
    Snapshot {
        /// The file.
        name: String,
        /// Where the snapshot starts running, or `None` for the address
        /// `END` gives, which may be on a later line. Its low 16 bits
        /// count, and a negative one is an error.
        start: Option<Ir>,
    },
    /// `SAVECPCSNA`: writes the device's memory as an Amstrad CPC snapshot,
    /// as it stands at this line.
    CpcSnapshot {
        /// The file.
        name: String,
        /// Where the snapshot starts running, as for
        /// [`Snapshot`](Self::Snapshot).
        start: Option<Ir>,
    },
    /// `SAVEDEV`: writes a span of the device's memory as it stands at this
    /// line, counted through its pages in order, whichever are mapped in.
    ///
    /// The page has to exist, and the span to lie inside the device. A
    /// length of 0 writes no file, with [`Warning::SavesNothing`].
    ///
    /// [`Warning::SavesNothing`]: super::Warning::SavesNothing
    Pages {
        /// The file.
        name: String,
        /// The page `offset` counts from.
        page: Ir,
        /// Where the span starts. It may be negative, or past the page.
        offset: Ir,
        /// How many bytes to write.
        length: Ir,
    },
    /// `SAVE3DOS`: writes a span of the 64K the CPU sees, as it stands at
    /// this line, as a +3DOS file.
    Plus3Dos {
        /// The file.
        name: String,
        /// Where the span starts.
        start: Ir,
        /// How many bytes to write: 1 or more, and none past $FFFF.
        length: Ir,
        /// What +3 BASIC takes the file to be: 0 for a program, 1 or 2 for
        /// an array of numbers or characters, and 3, the default, for CODE.
        file_type: Option<Ir>,
        /// The header's first parameter. `None` or -1 is $8000 for a
        /// program, `start` for CODE and $FFFF for an array.
        param1: Option<Ir>,
        /// The header's second parameter. `None` or -1 is `length`.
        param2: Option<Ir>,
    },
    /// `SAVEAMSDOS`: writes a span of the 64K the CPU sees, as it stands at
    /// this line, as an Amstrad CPC disk file.
    Amsdos {
        /// The file. The header leaves its own name for it empty.
        name: String,
        /// Where the span starts, which is also where the file loads.
        start: Ir,
        /// How many bytes to write: 1 or more, and none past $FFFF.
        length: Ir,
        /// Where the program starts running, or `None` for 0. Its low 16
        /// bits count, and more than those give [`Warning::Truncated`].
        ///
        /// [`Warning::Truncated`]: super::Warning::Truncated
        entry: Option<Ir>,
        /// The header's file type, or `None` for 2, a binary file. Its low 8
        /// bits count, with the same warning; SjASMPlus reads a negative one
        /// as -$1000, and so as 0.
        file_type: Option<Ir>,
    },
    /// `EMPTYTRD`: writes an empty TR-DOS disk of 80 tracks and two sides.
    EmptyTrDos {
        /// The disk file.
        name: String,
        /// The disk's label, padded with spaces.
        label: [u8; 8],
    },
    /// `SAVEHOB`: writes a span of the 64K the CPU sees, as it stands at this
    /// line, as a Hobeta file, a TR-DOS file kept with its header. It is
    /// written in whole sectors, with what follows the span in memory, up to
    /// $FFFF, in the rest of the last.
    Hobeta {
        /// The file.
        name: String,
        /// The TR-DOS name in the header: eight letters padded with spaces,
        /// and one for the type. For type `B` the header has the length where
        /// others have the start address.
        header: [u8; 9],
        /// Where the span starts: $4000 to $FFFF.
        start: Ir,
        /// How many bytes to write; a negative one is an error. `None`, 0 or
        /// more than there are is all up to $FFFF.
        length: Option<Ir>,
    },
    /// `SAVETRD`: puts a span of the 64K the CPU sees, as it stands at this
    /// line, in a file on a TR-DOS disk that exists.
    TrDos {
        /// The disk file.
        disk: String,
        /// The file on it.
        name: TrDosName,
        /// What happens to a file of that name already there.
        mode: TrDosMode,
        /// Where the span starts, or `None` where the line leaves it out,
        /// which is an error once the rest is read.
        start: Option<Ir>,
        /// How many bytes to write: 1 to $FF00, and none past $FFFF. `None`
        /// is an error too.
        length: Option<Ir>,
        /// The line a BASIC program starts itself at. Any other file, or one
        /// past 9999, gives [`Warning::TrDosAutostart`]. Negative is none.
        ///
        /// [`Warning::TrDosAutostart`]: super::Warning::TrDosAutostart
        autostart: Option<Ir>,
        /// How much of a BASIC program is the program, without its
        /// variables. `None` or -1 is all of it.
        program_length: Option<Ir>,
    },
    /// `EMPTYTAP`: starts a ZX Spectrum tape file afresh, with nothing on it.
    EmptyTap {
        /// The tape file.
        name: String,
    },
    /// `SAVETAP`: adds a block to a ZX Spectrum tape file, and its header if
    /// it has one, from the device's memory as it stands at this line. The
    /// file is started if there is none.
    ///
    /// A `CODE` or `BASIC` block with no value after its length is an
    /// [`Operation::SaveTape`](asm198x_ir::Operation::SaveTape) instead, which
    /// adds to the file in the same way.
    Tap {
        /// The tape file.
        name: String,
        /// What goes on it.
        block: TapBlock,
    },
    /// `SAVETAP` with no kind of block: starts a ZX Spectrum tape file
    /// afresh, with the device's memory on it as it stands at this line,
    /// behind a loader. It leaves out $5B00 to $5DFF, and gives
    /// [`Warning::TapeLeavesOut`] if the system variables there have changed.
    ///
    /// [`Warning::TapeLeavesOut`]: super::Warning::TapeLeavesOut
    TapeMachine {
        /// The tape file.
        name: String,
        /// Where the loader starts the program, cut to 16 bits but not
        /// negative. `None` is the address `END` gives, and an error if it
        /// gives none.
        start: Option<Ir>,
    },
    /// `SAVECDT`: writes a CPC tape file, or adds to one, from the device's
    /// memory as it stands at this line.
    CpcTape {
        /// The tape file.
        name: String,
        /// What goes on it.
        tape: CpcTape,
    },
    /// `SAVENEX`: fills in the ZX Spectrum Next program that
    /// [`NexCommand::Open`](asm198x_ir::NexCommand::Open) started. It is an
    /// error if none is open.
    Nex(NexStep),
    /// `BPLIST`: names the file every breakpoint in the program is listed
    /// in, those above this line too. SjASMPlus opens it on its second pass,
    /// and refuses a second.
    Breakpoints {
        /// The file.
        name: String,
        /// Whose breakpoints it holds.
        format: BreakpointFormat,
    },
    /// `SETBREAKPOINT`: lists a breakpoint, on the last pass. With no file
    /// to list it in it gives [`Warning::NoBreakpointFile`].
    ///
    /// [`Warning::NoBreakpointFile`]: super::Warning::NoBreakpointFile
    Breakpoint {
        /// Where it is, cut to 16 bits with a warning.
        address: Ir,
        /// When it stops, in the emulator's own words, which only MAME's
        /// and Fuse's files hold.
        condition: Option<String>,
    },
}

/// The emulator a [`FileCommand::Breakpoints`] file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum BreakpointFormat {
    /// Unreal Speccy.
    #[default]
    Unreal,
    /// ZEsarUX.
    Zesarux,
    /// MAME.
    Mame,
    /// Fuse.
    Fuse,
}

/// A file's name in a TR-DOS directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrDosName {
    /// Eight letters padded with spaces, and the extension.
    pub bytes: [u8; 11],
    /// Whether the extension is three letters, the last two of which go where
    /// a start address would.
    pub long: bool,
}

/// What [`FileCommand::TrDos`] does with a file of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrDosMode {
    /// Leaves it and adds another, with [`Warning::TrDosDuplicate`].
    ///
    /// [`Warning::TrDosDuplicate`]: super::Warning::TrDosDuplicate
    Add,
    /// Deletes it first: `|`.
    Replace,
    /// Adds the bytes to its end, in new sectors: `&`. The file has to exist.
    Append,
}

/// What [`FileCommand::Tap`] adds to a tape.
///
/// Every value but `flag` is 0 to $FFFF. Below that is the error
/// `[SAVETAP] Negative values are not allowed`, and above it
/// `[SAVETAP] Values higher than FFFFh are not allowed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapBlock {
    /// What comes before the data.
    pub header: TapHeader,
    /// Where the data starts, in the 64K the CPU sees.
    pub start: Ir,
    /// How many bytes to write. `None`, 0 or more than there are is all of
    /// them up to $FFFF.
    pub length: Option<Ir>,
}

/// The header of a [`TapBlock`]. A name's first 10 bytes count.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TapHeader {
    /// `BASIC`: a program.
    Basic {
        /// The name on the tape.
        name: String,
        /// The line it starts running at: below 16384, or $8000 for none.
        /// `None` is $8000.
        autostart: Option<Ir>,
        /// Its length without its variables, or `None` for all of it.
        program_length: Option<Ir>,
    },
    /// `NUMBERS` or `CHARS`: an array.
    Array {
        /// The name on the tape.
        name: String,
        /// Whether it holds characters.
        characters: bool,
        /// The variable's letter, of which the low 5 bits count: 1 is `A`.
        /// `None` and 0 are 1 too. Any but 1 to 26 is the error
        /// `[SAVETAP] Variable name out of range`.
        variable: Option<Ir>,
    },
    /// `CODE`: machine code.
    Code {
        /// The name on the tape.
        name: String,
        /// Where it loads, or `None` for where the data starts.
        load: Option<Ir>,
        /// The header's last word, or `None` for $8000.
        last: Option<Ir>,
    },
    /// `HEADLESS`: none.
    None {
        /// The byte before the data, or `None` for $FF. Any but 0 to 255 is
        /// the error `[SAVETAP] Invalid flag byte`.
        flag: Option<Ir>,
    },
}

/// What [`FileCommand::CpcTape`] puts on a tape.
///
/// A span's start and length are of the 64K the CPU sees: 1 byte or more, at
/// most $FFFF, and none past $FFFF. Breaking that is the error
/// `[SAVECDT] Invalid args.` and the form's syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CpcTape {
    /// `EMPTY`: starts the file afresh, with nothing on it.
    Empty,
    /// `FULL`: starts the file afresh, with the whole program on it behind a
    /// loader that sets the screen up.
    Full {
        /// Where the program starts running, or `None` for the address `END`
        /// gives. Without either, or when negative, that is the first byte
        /// of memory that isn't zero.
        start: Option<Ir>,
        /// The screen mode. `None` or 255 is mode 1 in the ROM's colours,
        /// whatever `colours` holds.
        mode: Option<Ir>,
        /// The border and then up to 16 inks, in the firmware's numbers.
        /// Those left out are 0.
        colours: Vec<Ir>,
    },
    /// `BASIC`: adds a BASIC program.
    Basic {
        /// The name on the tape, of which 16 bytes count.
        name: String,
        /// Where the span starts.
        start: Ir,
        /// How many bytes to write.
        length: Ir,
    },
    /// `CODE`: adds a binary file.
    Code {
        /// The name on the tape, of which 16 bytes count.
        name: String,
        /// Where the span starts, which is also where the file loads.
        start: Ir,
        /// How many bytes to write.
        length: Ir,
        /// Where the program starts running. `None` or a negative one is
        /// `start`.
        entry: Option<Ir>,
    },
    /// `HEADLESS`: adds a block with no header before it.
    Headless {
        /// Where the span starts.
        start: Ir,
        /// How many bytes to write.
        length: Ir,
        /// The byte before the data, or `None` for $16. Its low 8 bits count.
        sync: Option<Ir>,
        /// 0, the default, for the CPC's own kind of block, or 1 for a ZX
        /// Spectrum's.
        format: Option<Ir>,
    },
}

/// What [`FileCommand::Nex`] adds to a ZX Spectrum Next program.
///
/// A place is an 8K page, 0 to 223, and an offset from its start, which may
/// run on into later pages.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NexStep {
    /// `CFG`: the border colour, then the file handle, whether to keep the
    /// Next registers, and whether the program needs 2MB. Those left out are
    /// 0.
    Config(Vec<Ir>),
    /// `CFG3`: whether to write a checksum, then whether to keep the
    /// expansion bus on, and the address and size of a buffer for the command
    /// line: 1, 2 or 4 values. Those left out are 0. This makes the file V1.3.
    Config3(Vec<Ir>),
    /// `BAR`: whether to draw a loading bar and its colour, then the delays at
    /// the start and after each bank, and the bar's Y position. The delays are
    /// 0 if left out, and the position 254.
    Bar(Vec<Ir>),
    /// `BANK`: 16K banks to store, in this order.
    Banks(Vec<Ir>),
    /// `PALETTE`: the loading screen's palette, whatever the screen says.
    Palette(NexPalette),
    /// `SCREEN`: the loading screen.
    Screen(NexScreen),
    /// `COPPER`: where the 2048 bytes of copper code are. This makes the file
    /// V1.3.
    Copper([Ir; 2]),
    /// `CLOSE "file"…`: ends the program, with these files after it.
    Close(Vec<IncludedFile>),
}

/// The palette [`NexStep::Palette`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NexPalette {
    /// `NONE`: no palette.
    None,
    /// `DEFAULT`: Layer 2's own, with each colour's number as its value.
    Default,
    /// `MEM`: the 512 bytes at a place in memory.
    Memory([Ir; 2]),
    /// `BMP`: a picture's.
    Bmp(IncludedFile),
}

/// The loading screen [`NexStep::Screen`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NexScreen {
    /// `L2`, `L2_320`, `L2_640` and `LR`: pixels in memory.
    Memory {
        /// Which kind they are.
        pixels: NexPixels,
        /// Where they are. `None`, or a page of -1, is where the screen is
        /// shown from.
        data: Option<[Ir; 2]>,
        /// Where the palette is. `None`, or a page of -1, is no palette.
        palette: Option<[Ir; 2]>,
    },
    /// `SCR`: the ULA screen in bank 5.
    Ula,
    /// `SHC`: the Timex hi-colour screen in bank 5.
    HiColour,
    /// `SHR`: the Timex hi-res screen in bank 5, and its ink colour, 0 if
    /// left out.
    HiRes(Option<Ir>),
    /// `TILE`: a tilemap in bank 5.
    Tilemap {
        /// The Next registers `$6B`, `$6C`, `$6E` and `$6F`.
        registers: [Ir; 4],
        /// Whether to store bank 5 now. `None` is 1.
        store: Option<Ir>,
    },
    /// `BMP`: a picture.
    Bmp {
        /// The picture.
        picture: IncludedFile,
        /// Whether to take its palette. `None` is 1.
        save_palette: Option<Ir>,
        /// What the loader adds to the top half of each pixel, for a picture
        /// 256 pixels high. `None` or -1 is none.
        palette_offset: Option<Ir>,
    },
}

/// The kinds of pixels a [`NexScreen::Memory`] can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NexPixels {
    /// 256x192 Layer 2: 48K, shown from page 18.
    Layer2,
    /// 320x256 Layer 2: 80K, shown from page 18.
    Layer2x320,
    /// 640x256 Layer 2: 80K, shown from page 18.
    Layer2x640,
    /// 128x96 LoRes: 12K, shown from pages 10 and 11, 6K in each.
    LoRes,
}

/// A file a line reads, whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludedFile {
    /// Its name, as the source has it.
    pub name: String,
    /// What is in it.
    pub data: Vec<u8>,
}

/// What [`FileCommand::Open`] does with a file that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenMode {
    /// Empties it: `t`, and when no mode is given.
    Truncate,
    /// Writes over it from its start: `r`.
    Rewind,
    /// Writes after its end: `a`.
    Append,
}

/// What a `.WARNING` or `MESSAGE` line asks the assembler to say.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Message {
    /// A warning: the text of `.WARNING text` as written, or PasmoNext's
    /// "not a 8080 instruction", which a profile made by
    /// [`with_8080_warnings`](Profile::with_8080_warnings) gives each
    /// instruction the 8080 lacks.
    Warning(String),
    /// `MESSAGE items`: a line made of these pieces, printed on the last
    /// pass only, as PasmoNext prints it.
    Print(Vec<Piece>),
}

/// One item of a `MESSAGE` line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Piece {
    /// Text printed as it is: a string's contents, or a word or number as
    /// PasmoNext spells it, such as `A` or `000A`.
    Text(String),
    /// A value printed in four hex digits, or in decimal after `%d`: a name,
    /// or `$` or `PC`, the line's address.
    Value {
        /// The value, for the assembler to evaluate on the last pass.
        value: Ir,
        /// Whether `%d` asked for decimal.
        decimal: bool,
    },
}

/// PasmoNext's warning for an instruction the 8080 lacks.
const NOT_8080: &str = "not a 8080 instruction";

impl Lowered {
    /// `items`, and nothing else.
    pub(super) fn of(items: Vec<Item>) -> Self {
        Self {
            items,
            quirks: Vec::new(),
            scope: None,
            definition: None,
            message: None,
            warned: Vec::new(),
            displaced_page: None,
            label_page: None,
            label_offset: 0,
            file: None,
            mapping: None,
            relocation: None,
            fixed: Vec::new(),
            displaces: None,
            moving: Vec::new(),
            wraps: Vec::new(),
        }
    }
}

/// What a structure, `RB`, `RW`, `RSSET`, `STACK`, `SETBANK` or `SAVEBIN`
/// line defines or sets.
///
/// These are PasmoNext additions its manual does not describe; each rule was
/// measured on PasmoNext 0.1.3. The values depend on lines before, which
/// lowering does not keep, so the assembler gives them:
///
/// - between `STRUCT name` and `ENDS`, each field `name.field` is its offset,
///   and at `ENDS`, `name` is the structure's size;
/// - each `RB` or `RW` name is the reserve counter, which then moves on by its
///   size; `RSSET` sets the counter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Definition {
    /// `STRUCT name`: the lines up to `ENDS` are its fields.
    Struct(String),
    /// A field of the open structure: its own name, without the structure's,
    /// and how many bytes it takes.
    Field {
        /// The field's name, such as `xx` in `xx db 0`.
        name: String,
        /// How many bytes the field takes.
        size: i64,
    },
    /// `ENDS`: the open structure ends.
    EndStruct,
    /// `name RB n` or `name RW n`: `name` is the reserve counter, which moves
    /// on by `size` bytes.
    Reserve {
        /// The name reserved.
        name: String,
        /// How many bytes it reserves: `n` for `RB`, `2n` for `RW`.
        size: i64,
    },
    /// `RSSET n`: the reserve counter is now `n`.
    ReserveFrom(i64),
    /// `STACK n`: where a snapshot's stack starts. It changes no bytes.
    Stack(i64),
    /// `SETBANK address, bank`: from here, the 8K slot holding `address`
    /// holds memory bank `bank`. Each name defined after records the bank of
    /// its value's slot, for `??`. Both values read as PasmoNext reads an
    /// ordinary operand, and may be defined further on.
    Bank {
        /// An address in the slot.
        address: Ir,
        /// The bank the slot holds.
        bank: Ir,
    },
    /// `SAVEBIN "file", start, size`: write `size` bytes of memory from
    /// `start` to `file`, on the last pass, as memory stands at that line.
    SaveBinary {
        /// The file's name, without its quotes.
        file: String,
        /// The first address written.
        start: Ir,
        /// How many bytes are written.
        size: Ir,
    },
}

/// A change to the scopes names live in, from `LOCAL`, `PROC`, `ENDP` or
/// `PUBLIC`.
///
/// Lowering only reports these: the names in a line's statements are left as
/// written. The assembler keeps the scopes, because PasmoNext ties them to
/// its symbols and passes. Every macro call, `REPT` and `IRP` is a scope too;
/// the expander reports those through its host.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Scope {
    /// `LOCAL`: from the next line, these names are local to the innermost
    /// scope. Naming one twice in a scope changes nothing.
    Local(Vec<String>),
    /// `PROC`: a new scope starts.
    Proc,
    /// `ENDP`: the scope `PROC` started ends. It must be the innermost.
    Endp,
    /// `PUBLIC`: these names are listed in the public symbol file. It does
    /// not change what they mean.
    Public(Vec<String>),
}

impl Lowered {
    /// The warnings the line calls for: those its quirks call for, where
    /// what PasmoNext really assembled differs from what the source says,
    /// then those the tool gives for how it read the source.
    pub fn warnings(&self) -> impl Iterator<Item = String> + '_ {
        self.quirks
            .iter()
            .filter_map(Quirk::warning)
            .chain(self.warned.iter().map(Warning::message))
    }
}

/// Lowers `expr`, such as an `IF` condition or a `REPT` count the expander
/// asks about, to an IR expression whose value, kept to 16 bits, is the one
/// PasmoNext gives it. Names stay names; `DEFINED` is answered by `known`.
///
/// # Errors
///
/// A diagnostic, with its range in `expr`'s tree, if PasmoNext rejects the
/// expression.
pub fn expression(
    expr: &ast::Expr,
    profile: &Profile,
    known: &dyn Known,
) -> Result<Ir, Diagnostic> {
    expr::lower(expr, profile, known)
        .map_err(|problem| Diagnostic::new(problem.kind, problem.range, problem.message))
}

/// As [`expression`], with the names in `expr` read under `names`, as
/// SjASMPlus reads the names in an expression its runner evaluates: under
/// the module, the last label and the macro call, and a temporary label
/// reference as the definition it reaches.
///
/// # Errors
///
/// As [`expression`].
pub fn expression_in(
    expr: &ast::Expr,
    profile: &Profile,
    known: &dyn Known,
    names: &crate::expand::sjasmplus::Names,
) -> Result<Ir, Diagnostic> {
    let named = Named {
        known,
        naming: &names.0,
    };
    expression(expr, profile, &named)
}

/// Lowers `line` as PasmoNext 0.1.3 assembles it for `cpu`.
///
/// `known` answers for the values PasmoNext needs as soon as it reads the
/// line; everything else is left for the back end. `binaries` reads the
/// file an `INCBIN` names.
///
/// # Errors
///
/// A diagnostic, with its range in the line's [text](ActiveLine::text), if
/// PasmoNext rejects the line. Its kind is
/// [`Unsupported`](lang198x_syntax::DiagnosticKind::Unsupported) for a
/// directive PasmoNext accepts that is not lowered yet.
pub fn line(
    line: &ActiveLine,
    profile: &Profile,
    cpu: Cpu,
    known: &dyn Known,
    binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Lowered, Diagnostic> {
    let syntax = line.line();
    // `DEVICE ZXSPECTRUMNEXT` turns on the Next's instructions.
    let next_profile;
    let (profile, cpu) = if line.syntax().is_some_and(|options| options.next) {
        next_profile = profile.with_zxnext();
        (&next_profile, Cpu::Z80N)
    } else {
        (profile, cpu)
    };
    // SjASMPlus names the line's label and the names it uses under the
    // module, the last label and the macro call its runner says it is in.
    let named = line.naming().map(|naming| Named { known, naming });
    let known: &dyn Known = match &named {
        Some(named) => named,
        None => known,
    };
    // `.2` in the first column is a label SjASMPlus refuses, where after a
    // blank it repeats the line.
    if profile.is_sjasmplus()
        && let Some(name) = syntax.label().and_then(|label| label.name())
        && let Some(rest) = name.text().strip_prefix('.')
        && rest.starts_with(|c: char| c.is_ascii_digit())
    {
        let message = format!("Invalid character at start of labelname: {rest}");
        return Err(at_line(line, Problem::at(syntax, message)));
    }
    let label = syntax.label().and_then(|label| {
        let name = profile.grammar.name(label.name()?.text());
        Some(match line.naming() {
            Some(naming) => names::labelled(&name, label.is_quiet(), naming).name,
            None => name,
        })
    });
    let only_label = || Lowered {
        items: label
            .iter()
            .map(|name| Item {
                label: Some(name.clone()),
                op: None,
            })
            .collect(),
        quirks: Vec::new(),
        scope: None,
        definition: None,
        message: None,
        warned: Vec::new(),
        displaced_page: None,
        label_page: None,
        label_offset: 0,
        file: None,
        mapping: None,
        relocation: None,
        fixed: Vec::new(),
        displaces: None,
        moving: Vec::new(),
        wraps: Vec::new(),
    };
    // SjASMPlus warns of a label named as an operator word.
    let keyword = |name: Option<&String>| {
        name.filter(|name| profile.is_sjasmplus() && super::sjasmplus::warnings::is_keyword(name))
            .map(|name| Warning::OpKeyword(name.clone()))
    };
    let offset = |items: &[Item]| match syntax.label() {
        Some(label) if profile.is_sjasmplus() => {
            super::sjasmplus::label::offset(&label, items, cpu)
        }
        _ => Ok(0),
    };
    // Neither may have an offset, even one that would come to nothing.
    if profile.is_sjasmplus()
        && let Some(label) = syntax.label()
        && let Some(name) = label.name()
    {
        let what = match line.structure() {
            Some(Use::Instance(_)) => Some("Structure instance"),
            _ if names::is_temporary(name.text()) => Some("Temporary label"),
            _ => None,
        };
        if let Some(problem) = what.and_then(|what| super::sjasmplus::label::refused(&label, what))
        {
            return Err(at_line(line, problem));
        }
    }
    if line.label_only() {
        let mut lowered = only_label();
        lowered.label_offset = offset(&[]).map_err(|problem| at_line(line, problem))?;
        lowered.warned.extend(keyword(label.as_ref()));
        return Ok(lowered);
    }
    if line.in_struct() {
        return directive::field(syntax, profile, known)
            .map(|(definition, quirks)| Lowered {
                definition,
                quirks,
                ..Lowered::of(Vec::new())
            })
            .map_err(|problem| at_line(line, problem));
    }
    // A SjASMPlus structure the runner found: its `ENDS`, or an instance.
    let structure = line.structure().map(|used| match used {
        Use::Defined(structure) => Ok(super::sjasmplus::structure::defined(structure)),
        Use::Instance(structure) => {
            super::sjasmplus::structure::instance(syntax, structure, label.clone(), profile, known)
        }
    });
    let lowered = match structure {
        Some(lowered) => lowered,
        None => match syntax.statement() {
            None => Ok(only_label()),
            // SjASMPlus may turn one instruction into several: a fake, or one
            // repeated for each operand. The label takes the first.
            Some(Statement::Instruction(instruction)) if profile.is_sjasmplus() => {
                super::sjasmplus::instruction::lower(
                    &instruction,
                    profile,
                    cpu,
                    known,
                    line.syntax().unwrap_or_default(),
                )
                .map(|(real, warned)| {
                    let items = real
                        .into_iter()
                        .enumerate()
                        .map(|(at, lowered)| Item {
                            label: if at == 0 { label.clone() } else { None },
                            op: Some(lowered.op),
                        })
                        .collect();
                    Lowered {
                        warned,
                        fixed: opcode_value(&instruction, profile, known),
                        ..Lowered::of(items)
                    }
                })
            }
            Some(Statement::Instruction(instruction)) => {
                instruction::lower(&instruction, profile, cpu, known).map(|lowered| Lowered {
                    quirks: lowered.quirks,
                    message: (profile.warns_8080() && !instruction::is_8080(&lowered.op, cpu))
                        .then(|| Message::Warning(NOT_8080.to_owned())),
                    ..Lowered::of(vec![Item {
                        label: label.clone(),
                        op: Some(lowered.op),
                    }])
                })
            }
            Some(Statement::Directive(d)) if profile.is_sjasmplus() => {
                let lowered = super::sjasmplus::directive::lower(
                    &d,
                    label.clone(),
                    profile,
                    known,
                    line,
                    binaries,
                );
                match lowered {
                    // `DEFDEVICE` may make the device further down, so what
                    // needs one is refused only in the last pass.
                    Err(_) if line.device().is_none() && !known.last_pass() => {
                        Ok(super::sjasmplus::directive::label_only(label.clone()))
                    }
                    lowered => lowered,
                }
            }
            Some(Statement::Directive(d)) => {
                directive::lower(&d, label.clone(), profile, known, binaries)
            }
            Some(Statement::MacroCall(call)) => Err(Problem::at(
                &call,
                format!(
                    "unknown instruction `{}`: it is not an instruction or a macro defined above",
                    call.name().map(|t| t.text().to_owned()).unwrap_or_default()
                ),
            )),
        },
    };
    lowered
        .and_then(|mut lowered| {
            lowered.label_offset = offset(&lowered.items)?;
            Ok(lowered)
        })
        .map(|mut lowered| {
            // A name the tool strips other than as its manual says.
            if let Some(ignored) = profile.grammar.name_ignores {
                let differs = syntax
                    .syntax()
                    .descendants()
                    .filter_map(|element| element.into_token())
                    .filter(|token| token.kind() == kinds::IDENT)
                    .any(|token| {
                        let text = token.text();
                        let manual: String = text.chars().filter(|&c| c != ignored).collect();
                        crate::profile::strip(text, ignored) != manual
                    });
                if differs {
                    lowered.quirks.push(Quirk::NameStripped);
                }
            }
            // Text the tool never reads, kept by the parser as `IGNORED`.
            if syntax
                .syntax()
                .children()
                .any(|child| child.kind() == kinds::IGNORED)
            {
                lowered.quirks.push(Quirk::RestIgnored);
            }
            if profile.is_sjasmplus() {
                lowered
                    .warned
                    .extend(super::sjasmplus::warnings::quoted(syntax, profile));
                lowered
                    .warned
                    .extend(super::sjasmplus::warnings::pairs(syntax, profile, known));
                let defined = match line.structure() {
                    Some(Use::Defined(structure)) => Some(&structure.name),
                    _ => label.as_ref(),
                };
                lowered.warned.extend(keyword(defined));
                lowered.warned.retain(|warning| !line.silences(warning));
            }
            lowered
        })
        .map_err(|problem| at_line(line, problem))
}

/// The label a SjASMPlus line defines, as `SIZEOF` sees it. A temporary
/// label is none, and neither is a line with no label.
///
/// SjASMPlus defines a line's label before it reads the rest, so a count the
/// label ends has its size by then; but [`Size::None`]'s after.
#[must_use]
pub fn label_size(line: &ActiveLine) -> Option<LabelSize> {
    let source = line.line();
    let size = match line.structure() {
        Some(Use::Defined(structure)) => {
            return Some(LabelSize {
                name: structure.name.clone(),
                local: false,
                size: Size::Fixed(structure.size()),
            });
        }
        Some(Use::Instance(structure)) => Size::Fixed(structure.size()),
        None if line.in_struct() => return None,
        None => match source.statement() {
            Some(Statement::Directive(directive))
                if !line.label_only() && super::sjasmplus::directive::assigns(&directive) =>
            {
                Size::None
            }
            _ => Size::Counted,
        },
    };
    let label = source.label()?;
    // Nor has a label inside an instruction one.
    let size = match label.offset() {
        None | Some(ast::LabelOffset::Bytes(0)) => size,
        Some(_) => Size::None,
    };
    let written = label.name()?;
    let written = written.text();
    if names::is_temporary(written) {
        return None;
    }
    let defined = names::labelled(written, label.is_quiet(), line.naming()?);
    Some(LabelSize {
        name: defined.name,
        local: defined.local,
        size,
    })
}

/// `Known` for a line SjASMPlus names: each name resolves as
/// `SearchLabel` finds it, the first of its qualified forms the table holds.
struct Named<'a> {
    known: &'a dyn Known,
    naming: &'a Naming,
}

impl Known for Named<'_> {
    fn defined(&self, name: &str) -> bool {
        self.known.defined(name)
    }

    fn value(&self, name: &str) -> Option<i64> {
        self.known.value(name)
    }

    fn pc(&self) -> Option<i64> {
        self.known.pc()
    }

    fn bank(&self, name: &str) -> Option<i64> {
        self.known.bank(name)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        self.known.place(place)
    }

    fn resolve(&self, name: &str) -> String {
        names::resolve(name, self.naming, &|candidate| {
            self.known.defined(candidate)
        })
    }

    fn uses(&self, name: &str) {
        self.known.uses(name);
    }

    fn last_pass(&self) -> bool {
        self.known.last_pass()
    }

    fn trdos_file(&self, disk: &[u8], name: &TrDosName) -> TrDosLookup {
        self.known.trdos_file(disk, name)
    }

    fn most_bytes(&self) -> Option<usize> {
        self.known.most_bytes()
    }
}

/// `problem`, found in `line`'s tree, as a diagnostic in the line's text.
fn at_line(line: &ActiveLine, problem: Problem) -> Diagnostic {
    let range = TextRange::at(
        problem
            .range
            .start()
            .checked_add(line.offset())
            .unwrap_or(problem.range.start()),
        problem.range.len(),
    )
    .unwrap_or(problem.range);
    Diagnostic::new(problem.kind, range, problem.message)
}

#[cfg(test)]
mod tests;

/// The value an instruction's opcode holds: a bit's number, a restart's
/// address or an interrupt mode, in a relocated block.
fn opcode_value(instruction: &ast::Instruction, profile: &Profile, known: &dyn Known) -> Vec<Ir> {
    let holds = instruction.mnemonic().is_some_and(|word| {
        let word = super::sjasmplus::bare(word.text());
        ["bit", "res", "set", "rst", "im"]
            .iter()
            .any(|held| word.eq_ignore_ascii_case(held))
    });
    if !holds || known.place(Place::Relocating).is_none() {
        return Vec::new();
    }
    let first = instruction.operands().next();
    first
        .and_then(|operand| operand.expr())
        .and_then(|expr| super::sjasmplus::expr::lower(&expr, profile, known).ok())
        .into_iter()
        .collect()
}
