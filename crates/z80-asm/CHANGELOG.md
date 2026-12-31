# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.77](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.76...lang198x-z80-asm-v0.3.77) - 2026-12-31

### Added

- **Editors can list what a dialect knows.** `Profile` now gives its
  instructions, directives, registers and conditions, so a tool can suggest
  them without a list of its own. `SAVETAP` is there for SjASMPlus and not
  for PasmoNext, and SjASMPlus's Z80N instructions appear only for a Next
  ([#258](https://github.com/lang198x/z80-asm/pull/258)).

## [0.3.76](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.75...lang198x-z80-asm-v0.3.76) - 2026-12-29

### Performance

- **Large blocks of space, such as `ds 32768,$FF`,** no longer build an expression for every
  byte when the fill is a number
  ([#255](https://github.com/lang198x/z80-asm/pull/255)).

## [0.3.75](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.74...lang198x-z80-asm-v0.3.75) - 2026-12-29

### Fixed

- **PasmoNext 0.1.3 operand tails.** `add hl,a` and the Next's numeric `push` now keep and warn about unused text after their operands, including an extra comma or an incomplete expression. The lexer still reports invalid tokens. See [#180](https://github.com/lang198x/z80-asm/issues/180).

## [0.3.74](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.73...lang198x-z80-asm-v0.3.74) - 2026-12-25

### Fixed

- **`DS 0` in the last byte of memory** now takes the address from `$10000`
  back to 0, as SjASMPlus 1.24.0 does. So does any block whose own bytes fill
  it, such as `DS 1,5`, and an empty block in a structure. `Lowered::wraps`
  says after which statements ([#249](https://github.com/lang198x/z80-asm/pull/249)).
- **`x @EQU 5` and `x @DEFL 5`** are refused, as in SjASMPlus, which reads
  neither word after an `@`.

## [0.3.73](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.72...lang198x-z80-asm-v0.3.73) - 2026-12-24

### Added

- **SjASMPlus's `OPT --syntax=i`.** Instructions, directives and registers
  then count in any mix of capitals and small letters, such as `Ld Hl,5`. As
  in SjASMPlus, conditions, operators, `EQU` and the words that end an `IF` or
  a `MACRO` still need one case or the other
  ([#246](https://github.com/lang198x/z80-asm/pull/246)).
- **SjASMPlus's warning switches.** `OPT -Wno-out0` turns a named warning
  off, `-Wout0` turns it back on, and `-Wall` and `-Wno-all` set them all,
  including the two that start off: `rdlow`, for `ld a,(5)`, and `decimalz`,
  for `1.0`. SjASMPlus keeps them from pass to pass, so an assembler reads
  `Runner::warning_switches` after each pass and gives it to the next
  ([#246](https://github.com/lang198x/z80-asm/pull/246)).
- **The R800's multiplies in SjASMPlus source.** `mulub a,b` and
  `muluw hl,bc`, which the MSX turbo R's processor has, are now lowered. They
  were recognised but always refused
  ([#246](https://github.com/lang198x/z80-asm/pull/246)).

## [0.3.72](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.71...lang198x-z80-asm-v0.3.72) - 2026-12-24

### Fixed

- **`SAVENEX` checks the device first.** Without `DEVICE ZXSPECTRUMNEXT`, every
  `SAVENEX` line now gives SjASMPlus's message about the device, not one about
  its command. ([#244](https://github.com/lang198x/z80-asm/pull/244))

## [0.3.71](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.70...lang198x-z80-asm-v0.3.71) - 2026-12-24

### Added

- **The rest of SjASMPlus's `SAVENEX`.** `CFG`, `CFG3`, `BAR`, `BANK`,
  `COPPER`, `PALETTE`, `SCREEN` and `CLOSE` with files are lowered to
  `FileCommand::Nex`, with the files they name read. `OPEN`, `CORE`, `AUTO` and
  a plain `CLOSE` stay the operations they were.
  ([#242](https://github.com/lang198x/z80-asm/pull/242))

## [0.3.70](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.69...lang198x-z80-asm-v0.3.70) - 2026-12-24

### Fixed

- **SjASMPlus `label+1:` and `label+*:`.** Both forms were read, but the offset was dropped, so a program that changes its own code got the wrong address with no warning. `Lowered::label_offset` now says how far past its address the label is, for the assembler to add. `label+*` before an instruction with no value to change is refused, as SjASMPlus refuses it. ([#240](https://github.com/lang198x/z80-asm/pull/240))
- **Labels named after a condition.** `ld hl,m` works when `m`, `p`, `s`, `z`, `nz`, `po`, `pe`, `nc` or `ns` is a label. These were refused anywhere but in a jump. ([#240](https://github.com/lang198x/z80-asm/pull/240))
- **`HEX`, `DH` and `DEFH` with spaces between bytes.** `hex 20 50 49` works without quotes. ([#240](https://github.com/lang198x/z80-asm/pull/240))
- **A `DEFARRAY` index with a macro argument in it.** `a[.n+i?]` waits for `i?` instead of being refused as out of range. ([#240](https://github.com/lang198x/z80-asm/pull/240))

## [0.3.69](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.68...lang198x-z80-asm-v0.3.69) - 2026-12-24

### Added

- **SjASMPlus `ENCODING`.** After `ENCODING "dos"`, text saved as Windows-1251 is changed to DOS-866, until `ENCODING "win"`. ([#238](https://github.com/lang198x/z80-asm/pull/238))

## [0.3.68](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.67...lang198x-z80-asm-v0.3.68) - 2026-12-24

### Added

- **SjASMPlus `INCTRD`.** It includes a file from a TR-DOS disk. An assembler finds the file through `Known::trdos_file`; without it `INCTRD` is refused. ([#236](https://github.com/lang198x/z80-asm/pull/236))
- **SjASMPlus `SAVEHOB`.** `FileCommand::Hobeta` tells an assembler to write a TR-DOS file with its header. ([#236](https://github.com/lang198x/z80-asm/pull/236))
- **SjASMPlus `BINARY` and `INSERT`.** Both are other names for `INCBIN`. ([#236](https://github.com/lang198x/z80-asm/pull/236))

## [0.3.67](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.66...lang198x-z80-asm-v0.3.67) - 2026-12-24

### Added

- **SjASMPlus `DEFDEVICE`.** A program can define a device of its own, with its slot size, its pages and the page each slot starts with. `Runner::first_pages`, `defined_devices`, `set_defined_devices` and `knows_device` tell an assembler about it. ([#232](https://github.com/lang198x/z80-asm/pull/232))
- **SjASMPlus `EQU value,page`.** The page is in `Lowered::label_page`. `SETBRK` and `CLRBRK` for the CSpect emulator, and the conditions `S` and `NS` after `JP` and `CALL`, are read too. ([#233](https://github.com/lang198x/z80-asm/pull/233))
- **SjASMPlus `HEXOUT`, `HEXEND` and `EXPORT`.** `FileCommand::OpenHex` and `CloseHex` tell an assembler when to write Intel HEX, and `FileCommand::Export` lists a label's value. ([#234](https://github.com/lang198x/z80-asm/pull/234))
- **SjASMPlus `INCHOB`.** It includes the data of a Hobeta file, a TR-DOS file kept with its header. ([#234](https://github.com/lang198x/z80-asm/pull/234))

### Fixed

- **SjASMPlus labels that look like registers.** `Hl`, `Bc` or `Nz` is a label: SjASMPlus reads a register or condition only in capitals or in small letters. `ld hl,Hl` was assembled as if it named the register. ([#233](https://github.com/lang198x/z80-asm/pull/233))
- **SjASMPlus `RET S` and `RET NS`.** They lost their condition, and are now `RET M` and `RET P`. ([#233](https://github.com/lang198x/z80-asm/pull/233))

## [0.3.66](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.65...lang198x-z80-asm-v0.3.66) - 2026-12-24

### Added

- **SjASMPlus `SAVETAP` of the whole machine.** With no kind of block, `SAVETAP "file"[,start]` lowers to `FileCommand::TapeMachine`. It was refused. ([#229](https://github.com/lang198x/z80-asm/pull/229))

### Fixed

- **SjASMPlus labels after `!`.** `!name:` no longer becomes the label that later `.local` names go under, and `!name MACRO` is refused. `ast::Label::is_quiet` says whether the `!` is there. ([#230](https://github.com/lang198x/z80-asm/pull/230))

## [0.3.65](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.64...lang198x-z80-asm-v0.3.65) - 2026-12-24

### Added

- **SjASMPlus `BPLIST` and `SETBREAKPOINT`.** `FileCommand::Breakpoints` names the file a program's breakpoints are listed in and the emulator it is for, and `FileCommand::Breakpoint` carries each one, with its condition. `SETBP` is the same as `SETBREAKPOINT`. ([#227](https://github.com/lang198x/z80-asm/pull/227))

## [0.3.64](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.63...lang198x-z80-asm-v0.3.64) - 2026-12-24

### Added

- **SjASMPlus `OPT --dirbol`.** Directives may start in column 0, except `END`, which stays a label there. ([#225](https://github.com/lang198x/z80-asm/pull/225))
- **SjASMPlus `OPT --syntax=s`.** Defines and macro arguments replace only whole names, not the parts between underscores. ([#225](https://github.com/lang198x/z80-asm/pull/225))

## [0.3.63](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.62...lang198x-z80-asm-v0.3.63) - 2026-12-24

### Added

- **SjASMPlus `TEXT` members.** A structure's `TEXT` member takes default bytes in braces, and an instance can give its own. ([#223](https://github.com/lang198x/z80-asm/pull/223))
- **SjASMPlus words with `@`.** An instruction or directive with `@` before it, such as `@djnz`, is used even where a macro has its name. ([#223](https://github.com/lang198x/z80-asm/pull/223))

## [0.3.62](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.61...lang198x-z80-asm-v0.3.62) - 2026-12-24

### Added

- **SjASMPlus tapes.** `EMPTYTAP` is read, and so are the `NUMBERS`, `CHARS` and `HEADLESS` blocks of `SAVETAP` and the values after a block's length. Each gives the new `FileCommand::EmptyTap` or `FileCommand::Tap`. ([#221](https://github.com/lang198x/z80-asm/pull/221))

## [0.3.61](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.60...lang198x-z80-asm-v0.3.61) - 2026-12-24

### Added

- **SjASMPlus names in Lua scripts.** `Runner::read_define` gives a script the values of `__LINE__` and `__COUNTER__`, and `Runner::inject_at` numbers a line by where the script gave it. ([#219](https://github.com/lang198x/z80-asm/pull/219))

### Fixed

- **SjASMPlus `__FILE__` and `__BASE_FILE__`.** They name a file without its folder, as SjASMPlus does. ([#219](https://github.com/lang198x/z80-asm/pull/219))

## [0.3.60](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.59...lang198x-z80-asm-v0.3.60) - 2026-12-24

### Fixed

- **SjASMPlus label uses.** `Known::uses` tells an assembler each label a line reads, so it can answer `IFUSED` and `IFNUSED`. The runner now asks about a label by its full name, and never with no name. ([#217](https://github.com/lang198x/z80-asm/pull/217))
- **SjASMPlus structure padding.** Padding with no fill byte is reserved space, not zeros, so a device's memory can keep what was there. ([#217](https://github.com/lang198x/z80-asm/pull/217))

## [0.3.59](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.58...lang198x-z80-asm-v0.3.59) - 2026-12-24

### Added

- **SjASMPlus `EMPTYTRD` and `SAVETRD`.** They are now read and checked, with
  SjASMPlus 1.24.0's messages and its warnings about file names, and arrive as
  `FileCommand::EmptyTrDos` and `FileCommand::TrDos` for the assembler to
  write the TR-DOS disk
  ([#215](https://github.com/lang198x/z80-asm/pull/215)).

## [0.3.58](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.57...lang198x-z80-asm-v0.3.58) - 2026-12-24

### Added

- **SjASMPlus `SAVECDT`.** All five forms, `FULL`, `EMPTY`, `BASIC`,
  `CODE` and `HEADLESS`, are now read and checked, with SjASMPlus 1.24.0's
  messages, and arrive as `FileCommand::CpcTape` for the assembler to write
  the Amstrad CPC tape
  ([#213](https://github.com/lang198x/z80-asm/pull/213)).

## [0.3.57](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.56...lang198x-z80-asm-v0.3.57) - 2026-12-24

### Added

- **SjASMPlus `SAVECPCSNA`.** It is now read and checked, with SjASMPlus
  1.24.0's messages, and arrives as `FileCommand::CpcSnapshot` for the
  assembler to write the Amstrad CPC snapshot. A comma with no start address
  after it is an error, where SjASMPlus writes no file and says nothing
  ([#211](https://github.com/lang198x/z80-asm/pull/211)).

## [0.3.56](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.55...lang198x-z80-asm-v0.3.56) - 2026-12-24

### Added

- **SjASMPlus `SAVEAMSDOS`.** It is now read and checked, with SjASMPlus
  1.24.0's messages, and arrives as `FileCommand::Amsdos` for the assembler to
  write the Amstrad CPC file
  ([#209](https://github.com/lang198x/z80-asm/pull/209)).

## [0.3.55](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.54...lang198x-z80-asm-v0.3.55) - 2026-12-24

### Added

- **SjASMPlus `SAVEDEV` and `SAVE3DOS`.** Both are now read and checked, with
  SjASMPlus 1.24.0's messages. They arrive as `FileCommand::Pages` and
  `FileCommand::Plus3Dos`, for the assembler to write the file. `FileCommand`
  can now be compared and printed for debugging
  ([#207](https://github.com/lang198x/z80-asm/pull/207)).

## [0.3.54](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.53...lang198x-z80-asm-v0.3.54) - 2026-12-24

### Added

- **SjASMPlus source that is not UTF-8.** `expand::sjasmplus::source` reads a
  file in Latin-1 or a code page as SjASMPlus does: each byte in a string stays
  the byte that was in the file. A file in UTF-16 or UTF-32 is refused with
  SjASMPlus's message ([#205](https://github.com/lang198x/z80-asm/pull/205)).

## [0.3.53](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.52...lang198x-z80-asm-v0.3.53) - 2026-12-23

### Added

- **SjASMPlus's relocation.** `RELOCATE_START`, `RELOCATE_END` and
  `RELOCATE_TABLE` are read, and `NOREL` keeps a value from moving with the
  block. `Lowered::relocation`, `Lowered::fixed`, `Lowered::displaces` and
  `Lowered::moving` give an assembler what it needs to build the table
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).
- **A live `__WARNINGS__`.** `Runner::set_warning_count` lets an assembler
  keep SjASMPlus's count up to date as it gives warnings
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).

### Fixed

- **Local names in SjASMPlus assignments.** In `next equ .loop`, `.loop`
  belongs to the label before `next`, as it does in SjASMPlus. It was looked
  up under `next` and refused. `=`, `DEFL` and the address in `name STRUCT =
  .loop` are fixed too ([#203](https://github.com/lang198x/z80-asm/pull/203)).
- **Silenced warnings in SjASMPlus structures.** An `-ok` comment on a member's
  line now silences its warning
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).

## [0.3.52](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.51...lang198x-z80-asm-v0.3.52) - 2026-12-23

### Fixed

- **A SjASMPlus jump may go to a label named like a register,** as in `call b`,
  `jr nz,hl` and `djnz (c)`. `jp hl`, `jp ix` and `jp iy` mean `jp (hl)` and so
  on. All were refused before ([#201](https://github.com/lang198x/z80-asm/pull/201)).

## [0.3.51](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.50...lang198x-z80-asm-v0.3.51) - 2026-12-23

### Added

- **SjASMPlus's `{address}` and `{b address}` are lowered.** They ask for the new
  `Place::Memory`, a word or a byte of the device's memory as the lines before
  have left it. The `b` counts only straight after the brace with a blank after
  it, as in SjASMPlus ([#199](https://github.com/lang198x/z80-asm/pull/199)).

## [0.3.50](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.49...lang198x-z80-asm-v0.3.50) - 2026-12-23

### Added

- **SjASMPlus's `SIZEOF` is read.** It asks for the new `Place::LabelSize`.
  `lower::label_size` says what a line's label counts as, and
  `Runner::take_size_marks` gives the `::` and `:.:` marks and where macros,
  files and modules start and end ([#197](https://github.com/lang198x/z80-asm/pull/197)).

## [0.3.49](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.48...lang198x-z80-asm-v0.3.49) - 2026-12-23

### Added

- **SjASMPlus's `SAVESNA` is read,** as a new `FileCommand::Snapshot`. A comma
  with no start address after it is an error, where SjASMPlus writes no file
  and says nothing
  ([#195](https://github.com/lang198x/z80-asm/pull/195)).
- **`Runner::open_device` says which device a SjASMPlus program has open,** and
  its RAMTOP. SjASMPlus opens a device named in capitals again as it was left,
  and makes one named in small letters afresh
  ([#195](https://github.com/lang198x/z80-asm/pull/195)).

## [0.3.48](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.47...lang198x-z80-asm-v0.3.48) - 2026-12-23

### Added

- **SjASMPlus's `MMU` is read.** The pages it maps, its `e`, `w` and `n`
  options and its address are in the new `Lowered::mapping`
  ([#193](https://github.com/lang198x/z80-asm/pull/193)).
- **SjASMPlus's `ORG address,page` is read,** as an `ORG` and a `PAGE`
  ([#193](https://github.com/lang198x/z80-asm/pull/193)).

## [0.3.47](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.46...lang198x-z80-asm-v0.3.47) - 2026-12-23

### Added

- **SjASMPlus's `OUTPUT` and its like are read.** `OUTPUT`, `OUTEND`, `SIZE`,
  `FPOS`, `TAPOUT` and `TAPEND` say what to do with the file assembled bytes
  go to, in the new `Lowered::file`
  ([#191](https://github.com/lang198x/z80-asm/pull/191)).

## [0.3.46](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.45...lang198x-z80-asm-v0.3.46) - 2026-12-23

### Added

- **SjASMPlus's `DISP` blocks are lowered.** `DISP`, `PHASE` and `TEXTAREA`,
  with or without a page, and the words that end them, become `PseudoPc`
  operations, and `Lowered::displaced_page` carries the page
  ([#189](https://github.com/lang198x/z80-asm/pull/189)).
- **The `$$` forms are lowered.** `$$`, `$$$` and `$$$$`, alone or before a
  label, ask the host for a page or a physical address through `Known::place`
  ([#189](https://github.com/lang198x/z80-asm/pull/189)).

## [0.3.45](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.44...lang198x-z80-asm-v0.3.45) - 2026-12-23

### Added

- **SjASMPlus instructions with several pairs of operands assemble.**
  `ld b,4,c,6` is two loads, and `in`, `out`, `nextreg`, `jp`, `jr` and `call`
  take pairs the same way. So do `in f,(c)`, `in (c)` and `in a,5`
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).

### Fixed

- **SjASMPlus values may start with a parenthesis under `OPT --syntax=b`.**
  `ld b,(COUNT-1)*2` is a value, as only parentheses around a whole operand
  mean memory. It was refused, which stopped SpecNext Invaders assembling.
  `jp (5)+1`, `in a,(5)+1`, `add hl,(5)` and `nextreg (5),a` assemble too
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
- **Structures keep their kind in SjASMPlus symbol maps.** A structure's name
  and members are marked as a structure's, and the members of an instance are
  labels at their addresses. All were written as constants
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
- **`.2` in the first column is refused.** SjASMPlus reads it as a label with
  a bad name, not as a repeat
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).

## [0.3.44](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.43...lang198x-z80-asm-v0.3.44) - 2026-12-23

### Added

- SjASMPlus: `.END` and `END`, a `DS` or `BLOCK` with a negative length,
  `OPT --zxnext` and `--zxnext=cspect`, `CSPECTMAP` with no name, and the
  Next's `MUL`, `BREAK` and `EXIT`, and `EXA`, `EXD` and `INF`. `Runner::included_at` and `file_count`
  say where each included file was asked for
  ([#185](https://github.com/lang198x/z80-asm/pull/185)).

### Fixed

- SjASMPlus: `DC`, `DZ`, `DM` and `BYTE` no longer warn that a long string is
  truncated. A number label given to `DEFL`, `=` or `EQU`, and
  `SLDOPT COMMENT` with no words, are refused as SjASMPlus refuses them
  ([#185](https://github.com/lang198x/z80-asm/pull/185)).

## [0.3.43](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.42...lang198x-z80-asm-v0.3.43) - 2026-12-23

### Fixed

- **`::` and `:.:` between statements assemble,** as in SjASMPlus 1.24.0,
  which reads each as a line that does nothing. `db 1 :: db 2` was refused as
  not supported yet
  ([#183](https://github.com/lang198x/z80-asm/pull/183)).

## [0.3.42](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.41...lang198x-z80-asm-v0.3.42) - 2026-12-23

### Added

- **`INCLUDELUA`, and the rest of what a Lua host needs.** The SjASMPlus
  runner hands an `INCLUDELUA` file to a host that runs Lua, as it does a
  `LUA` block, with the file's path in `LuaBlock::path`. A host can now
  evaluate an expression (`Runner::calculate`), read a label
  (`Runner::label_value`) and name one it defines (`Runner::name_label`), all
  under the names in force where the script is
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).
- **A limit on what one `BLOCK` or `DS` makes.** A host that says so in
  `Known::most_bytes` has an over-long one refused before its bytes are made
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).

### Fixed

- **`ENDLUA` in a macro is placed where it is written.** `LuaBlock::end` gave
  the macro's call, so the `luamc` warning named the wrong line. A line break
  in a line a script gives is now a blank, as SjASMPlus 1.24.0 reads it
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).

## [0.3.41](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.40...lang198x-z80-asm-v0.3.41) - 2026-12-23

### Fixed

- **PasmoNext's `#$12` is read as the number 12h.** PasmoNext 0.1.3 lets `$`
  separate a `#` from its digits, so source written with `#$` after an
  instruction, such as `jp c,#$1234` or `nextreg #$12,a`, assembles there.
  It was refused here with "'#' is not allowed here"
  ([#177](https://github.com/lang198x/z80-asm/pull/177)).
- **Operands after the Next's `add hl,a` are ignored, with a warning,** as
  PasmoNext 0.1.3 ignores them: `add hl,a,b` is `add hl,a`. The same goes for
  `add ix,a`, `add iy,a`, `adc hl,a` and `sbc hl,a`, which PasmoNext already
  assembled as `add hl,a`
  ([#177](https://github.com/lang198x/z80-asm/pull/177)).

## [0.3.40](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.39...lang198x-z80-asm-v0.3.40) - 2026-12-22

### Fixed

- **A SjASMPlus macro that calls itself more than once no longer hangs the
  runner.** Past 512 nested calls it reported an error and carried on, so
  the calls doubled at every level. The run now stops there, as it does
  after 1 GiB of text. SjASMPlus 1.24.0 crashes not far past that depth
  ([#175](https://github.com/lang198x/z80-asm/pull/175)).

## [0.3.39](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.38...lang198x-z80-asm-v0.3.39) - 2026-12-04

### Added

- **SjASMPlus's runner hands `LUA` blocks to a host that runs Lua,**
  through a new `Host::runs_lua`: each block is read up to its `ENDLUA`
  in whole lines, as SjASMPlus 1.24.0 reads it, and given as an
  `ActiveLine` whose `lua()` is a `LuaBlock` with its script and passes.
  While the script runs, `Runner::inject` runs a line at once, as `_pc`
  and `_pl` do; `define_text`, `argument_text` and `set_define` read and
  set defines and macro arguments; and `module` gives the module. A new
  `Warning::LuaMachineCode` is SjASMPlus's `luamc` warning, for the host
  to give. A host that does not run Lua sees no change
  ([#168](https://github.com/lang198x/z80-asm/pull/168)).

## [0.3.38](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.37...lang198x-z80-asm-v0.3.38) - 2026-12-04

### Fixed

- **Names in what the SjASMPlus runner evaluates,** an `IF` condition, a
  `DUP` count, a `WHILE` condition and the like, are read as a line's are:
  under the module, the last label and the macro call, as SjASMPlus 1.24.0
  reads them. `Host::names` tells the host before each, and
  `lower::expression_in` reads an expression under them. A temporary
  label reference with its underscore, `1_b` or `2_f`, is now a value in
  any expression, not only a jump's
  ([#165](https://github.com/lang198x/z80-asm/pull/165)).

## [0.3.37](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.36...lang198x-z80-asm-v0.3.37) - 2026-12-04

### Added

- **SjASMPlus's `OPT --syntax=w`,** which makes every warning an error,
  where it was refused as not supported yet.
  `ActiveLine::warnings_are_errors` and `Runner::warnings_are_errors` say
  when it is on, for the assembler to refuse a warning with its text, as
  SjASMPlus 1.24.0 does; `OPT reset` turns it off again
  ([#161](https://github.com/lang198x/z80-asm/pull/161)).

## [0.3.36](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.35...lang198x-z80-asm-v0.3.36) - 2026-12-04

### Added

- **SjASMPlus's `[sldswap]`, `[noramtop]` and `[devramtop]` warnings,**
  from the runner, as SjASMPlus 1.24.0 gives them: a macro or included
  file that ends with `SLDOPT swapon` and `swapoff` unpaired; a RAMTOP
  given to a device that keeps none; and a device reopened with another
  RAMTOP, which only a name written in capitals can do. A pass that runs
  one `DEVICE` line only sets that device before the next pass begins, as
  SjASMPlus does: `Runner::global_device` and `Runner::set_global_device`
  carry it ([#159](https://github.com/lang198x/z80-asm/pull/159)).

## [0.3.35](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.34...lang198x-z80-asm-v0.3.35) - 2026-12-04

### Added

- **SjASMPlus's two `DG` warnings:** 1s written with more than one
  character, and a 1 written as `0`. SjASMPlus 1.24.0 gives each once an
  assembly; `Warning::is_once` says so, for the assembler to keep the
  first ([#157](https://github.com/lang198x/z80-asm/pull/157)).

## [0.3.34](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.33...lang198x-z80-asm-v0.3.34) - 2026-12-04

### Added

- **Warnings for an assembler to give, worded as SjASMPlus 1.24.0 words
  them:** `Warning::FileOrg`, an `ORG` that moves the address once bytes
  have gone to the output, and `Warning::LabelChanged`, a label whose value
  in the last pass differs from the pass before. `ActiveLine::silences`
  says whether `-ok` in the line's comment silences a warning, so an
  assembler can follow SjASMPlus for warnings of its own
  ([#154](https://github.com/lang198x/z80-asm/pull/154)).

## [0.3.33](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.32...lang198x-z80-asm-v0.3.33) - 2026-12-04

### Added

- **SjASMPlus's `[fwdref]` warning.** An `IF`, `IFN`, `ELSEIF` or `WHILE`
  condition using a label with no value yet in this pass is warned of,
  quoting the line as SjASMPlus 1.24.0 does for each directive. The
  runner asks its host through `Host::evaluate_condition`, which falls back
  to `evaluate` with no forward reference, and `Warning::is_early` marks it
  as one SjASMPlus gives before its last pass only
  ([#153](https://github.com/lang198x/z80-asm/pull/153)).

## [0.3.32](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.31...lang198x-z80-asm-v0.3.32) - 2026-12-03

### Added

- **Three more of the SjASMPlus runner's warnings,** each as SjASMPlus
  1.24.0 gives it: an empty macro argument or `DEFARRAY` item, quoting the
  line from where it starts; a `\` in an `INCLUDE` file name; and a
  structure member's default or `BLOCK` fill too wide for it, where the
  structure is defined
  ([#150](https://github.com/lang198x/z80-asm/pull/150)).

## [0.3.31](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.30...lang198x-z80-asm-v0.3.31) - 2026-12-03

### Added

- **`Runner::take_warnings`** gives the warnings SjASMPlus 1.24.0 gives
  for what its runner reads, each with where it was given: `OPT pop` with
  nothing pushed, `OPT reset push`, `UNDEFINE` of a name no `DEFINE` made,
  `ENDM` ending a `DUP`, `REPT` or `WHILE` body, and a module left open
  when the source ends. `Warning` is now also at `expand::Warning`, and
  builds without the `ir` feature
  ([#149](https://github.com/lang198x/z80-asm/pull/149)).

## [0.3.30](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.29...lang198x-z80-asm-v0.3.30) - 2026-12-03

### Added

- **SjASMPlus's warnings for structure instances.** An instance that
  takes a default too wide for its member warns of the cut, at every
  instance that takes it; a labelled instance at an address the
  structure's `ALIGN` does not divide warns that it is misaligned; and an
  instance at a designed address with no label warns that it does
  nothing, each as SjASMPlus 1.24.0 words it
  ([#147](https://github.com/lang198x/z80-asm/pull/147)).

## [0.3.29](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.28...lang198x-z80-asm-v0.3.29) - 2026-12-03

### Added

- **Two more of SjASMPlus's warnings.** A label, `EQU`, `DEFL` or
  structure whose full name is one of SjASMPlus 1.24.0's operator words,
  such as `low` or `XOR`, gives `[opkeyword]`. A `\` in the file name of
  `INCBIN`, `SAVEBIN`, `SAVETAP`, `SAVECPR`, `SAVENEX OPEN` or
  `CSPECTMAP` gives `[backslash]`, and becomes `/` in every file name, as
  SjASMPlus writes and reads them
  ([#145](https://github.com/lang198x/z80-asm/pull/145)).

## [0.3.28](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.27...lang198x-z80-asm-v0.3.28) - 2026-12-03

### Added

- **`-ok` in a SjASMPlus line's comment** silences the named warning
  before it, as SjASMPlus 1.24.0 does: `out (c),0 ; out0-ok` gives no
  warning. It is read from the comment that ends the line, from its `;` or
  `//`, so on a line split at colons only the last statement has it, and a
  macro's lines keep their own. `Warning::id` gives each warning's
  SjASMPlus name, where it has one
  ([#143](https://github.com/lang198x/z80-asm/pull/143)).

## [0.3.27](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.26...lang198x-z80-asm-v0.3.27) - 2026-12-03

### Added

- **SjASMPlus's `ABS`, `U16`, `NOREL`, `PAIR(hi,lo)`, `EXIST` and
  `?name`,** each as SjASMPlus 1.24.0 reads it: `EXIST` may put its name
  in parentheses, `PAIR` warns of a value too wide for a byte, and `?name`
  warns that it is deprecated. An operator word now counts only where a
  blank, a comment, the line's end or, after a prefix word, `(` follows
  it, so `low-5` is the label `low` minus 5
  ([#140](https://github.com/lang198x/z80-asm/pull/140)).
- **A SjASMPlus number's decimal part,** read and thrown away as SjASMPlus
  1.24.0 does: `1.5` is 1, warned of as `decimal part is ignored`. Its
  digits must be in the number's base, and after a suffix letter that sets
  the base, as in `12h.5`, the `.` is not part of the number
  ([#141](https://github.com/lang198x/z80-asm/pull/141)).

## [0.3.26](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.25...lang198x-z80-asm-v0.3.26) - 2026-12-03

### Fixed

- **SjASMPlus's `out (c),0`.** It assembles as the undocumented `ED 71`,
  with SjASMPlus 1.24.0's warning that a CMOS Z80 runs it as
  `out (c),255`, where it was refused. Any byte that comes to 0 counts, and
  any other value is still an illegal instruction
  ([#137](https://github.com/lang198x/z80-asm/pull/137)).
- **A SjASMPlus `ORG` outside 0 to $FFFF.** It is cut to 16 bits with
  SjASMPlus 1.24.0's truncation warning, as `dirORG` does without
  `--longptr`: `org $10000` is 0 and `org -1` is $FFFF. Asm198x refused it
  ([#138](https://github.com/lang198x/z80-asm/pull/138)).

## [0.3.25](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.24...lang198x-z80-asm-v0.3.25) - 2026-12-03

### Added

- **SjASMPlus's `SAVEBIN`, `SAVETAP`, `SAVECPR`, `SAVENEX`, `CSPECTMAP`,
  `LABELSLIST` and `SLDOPT`, as SjASMPlus 1.24.0 reads them.** Each
  becomes the operation Asm198x's engine answers from the device's
  memory once the assembly is finished, with 1.24.0's checks: a device
  for each, the Amstrad Plus for `SAVECPR`, and `SAVEBIN`'s ranges.
  `SAVETAP`'s forms other than `CODE` and `BASIC` with five values, and
  the `SAVENEX` commands other than `OPEN`, `CORE`, `AUTO` and `CLOSE`,
  are not lowered yet ([#135](https://github.com/lang198x/z80-asm/pull/135)).

## [0.3.24](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.23...lang198x-z80-asm-v0.3.24) - 2026-12-03

### Added

- **SjASMPlus's `DEVICE`, `SLOT`, `PAGE` and `INCBIN`, as SjASMPlus 1.24.0
  reads them.** The device table follows 1.24.0's `devices.cpp`, and the
  runner keeps the device from line to line. `SLOT` takes a slot's exact
  start address too; `SLOT` and `PAGE` without a device only warn; and
  `DEVICE ZXSPECTRUMNEXT` turns on the Next's instructions for the rest
  of the pass. `INCBIN` takes an offset and a length from either end of
  the file. `DEFDEVICE`, `MMU` and `ORG`'s page are not lowered yet
  ([#133](https://github.com/lang198x/z80-asm/pull/133)).

## [0.3.23](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.22...lang198x-z80-asm-v0.3.23) - 2026-12-03

### Fixed

- **A problem at the end of a SjASMPlus line now has a place.** An empty
  span where a value was expected, as after `ld a,`, covers no byte a file
  holds, so `Runner::locate` found nothing and the assembler reported it
  nowhere. It is now placed just after the line's last character
  ([#130](https://github.com/lang198x/z80-asm/pull/130)).

## [0.3.22](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.21...lang198x-z80-asm-v0.3.22) - 2026-12-03

### Added

- **SjASMPlus's `OPT`, as SjASMPlus 1.24.0 reads it.** The runner keeps
  the options from line to line, with `push`, `pop` and `reset`. Lowering
  honours `--syntax=a` (`,,` separates repeated instructions), `b` and `B`
  (what brackets mean), `f` and `F` or `--nofakes` (fake instructions
  warned of or refused, with the new `Warning::Fake`), `M` (`m` is
  `(hl)`) and `--reversepop`. `w`, `i`, `s`, `--dirbol`, `--zxnext` and
  `-W` are refused as not supported yet; `w` waits until every warning
  SjASMPlus gives is given here
  ([#129](https://github.com/lang198x/z80-asm/pull/129)).

## [0.3.21](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.20...lang198x-z80-asm-v0.3.21) - 2026-12-03

### Added

- **`Known::last_pass`, and SjASMPlus's division by zero.** A value
  SjASMPlus needs as it reads the line makes a division or remainder by
  zero 0, as its `ParseExpMul` does, and refuses it with "Division by
  zero" only when `last_pass` says this is the last pass. The method
  defaults to `true`, so an assembler that does not say lets nothing
  through ([#127](https://github.com/lang198x/z80-asm/pull/127)).

## [0.3.20](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.19...lang198x-z80-asm-v0.3.20) - 2026-12-03

### Added

- **SjASMPlus's structures, as SjASMPlus 1.24.0 builds them.** The runner
  reads `STRUCT` to `ENDS` itself, with each member's default evaluated
  as the line is read, and lowering defines the structure's size and
  member offsets and writes each instance: defaults or initialisers
  (nested, across lines or without braces), member labels, and `= address`
  instances that label without writing
  ([#125](https://github.com/lang198x/z80-asm/pull/125)).

## [0.3.19](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.18...lang198x-z80-asm-v0.3.19) - 2026-12-03

### Added

- **SjASMPlus's `ORG`, `EQU`, `DEFL`, `=` and `ALIGN`, as SjASMPlus 1.24.0
  reads them,** each with a leading dot too, rather than through PasmoNext's
  rules. `ORG`'s label is defined at the address before it, `ALIGN` takes a
  power of two, 4 if none is given, and skips the bytes without a fill
  byte, and `.EQU` now lowers ([#121](https://github.com/lang198x/z80-asm/pull/121)).
- **SjASMPlus's names, as SjASMPlus 1.24.0 gives them.** `MODULE`,
  `ENDMODULE` and `ENDMOD` nest modules; a label is qualified under the
  module, the last plain label or the macro call, with `@`, `!` and `@.`
  read as SjASMPlus reads them; and each name a line uses is found by
  SjASMPlus's search, a module's own name before a global one. Temporary
  labels (`1`, `1B`, `1F`) work in jumps, and any word in an expression is
  a name. The SjASMPlus runner gives each line its naming, and the new
  `Known::resolve` lets a host's names follow it; `Label::name` now gives a
  temporary label's digits ([#122](https://github.com/lang198x/z80-asm/pull/122)).
- **SjASMPlus's `DISPLAY`, as SjASMPlus 1.24.0 prints it.** Each value is
  printed as the option before it asks (`/H`, `/D`, `/A`, `/B` or `/C`),
  and the line becomes a note the assembler passes on
  ([#124](https://github.com/lang198x/z80-asm/pull/124)).

## [0.3.18](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.17...lang198x-z80-asm-v0.3.18) - 2026-12-03

### Added

- **SjASMPlus's data directives and `ASSERT`, as SjASMPlus 1.24.0 reads
  them.** `DB` and its spellings, `DW`, `DD`, `D24`, `DC`, `DZ`, the
  `ABYTE`s, `DH`, `DG` and `BLOCK`, each with a leading dot too, now lower
  through SjASMPlus's own table, `lower::sjasmplus::directive`, rather
  than PasmoNext's. Values go to the assembler whole, so it can give
  SjASMPlus's `value … is truncated` warning once it knows them; that now
  holds for SjASMPlus's byte operands too. `BLOCK`'s dropped bytes give the
  new `Warning::ShortBlock` ([#119](https://github.com/lang198x/z80-asm/pull/119)).

## [0.3.17](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.16...lang198x-z80-asm-v0.3.17) - 2026-12-02

### Changed

- **SjASMPlus values too wide for their place are cut down, as SjASMPlus
  cuts them.** A bit number, `rst` address or `im` mode is read as a byte
  first, with SjASMPlus's `value … is truncated to 8bit value` warning in
  the new `Warning::Truncated`, so `bit 256,e` is `bit 0,e`. `test`,
  `nextreg`, `push nn` and `add bc,nn` on the Z80N take any value, not
  only one that starts with a number or a name, as PasmoNext 0.1.3 wants.
  `add`, `adc` and `sbc` start over after each instruction, so
  `add hl,a,b` is `add hl,a : add a,b`; a bare `mirror` is `mirror a`; and
  an indexed shift or `res`/`set` copies only into a register
  ([#116](https://github.com/lang198x/z80-asm/pull/116)).

## [0.3.16](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.15...lang198x-z80-asm-v0.3.16) - 2026-12-02

### Changed

- **PasmoNext 0.1.3's instruction bugs are copied, not refused.** Under
  198x's new decision to copy the reference, bugs included, lines PasmoNext
  miscompiles now assemble to PasmoNext's bytes, each with a warning
  saying what PasmoNext does: `sbc hl,1234h` is the Next's `ADD HL,nn`,
  `ld h,ixh` is `LD IXH,IXH`, `rl ixh` has no displacement byte, `ret a`
  is `ret`, and the Next's `push nn` is written low byte first. Each is a
  new `Quirk` variant. The 8080 warning now falls as PasmoNext's does, on
  `out (n),a` and not on `jp (c)`. All 280,371 swept lines now match
  PasmoNext's bytes. Under SjASMPlus these lines are refused as before.
- **PasmoNext 0.1.3's line and directive bugs are copied, not refused.**
  Each is measured on PasmoNext and comes with a warning saying what it
  does:
  - text after `ORG`, `STACK`, `RSSET`, `ALIGN`, `SAVEBIN`, `STRUCT`,
    `ENDS`, `HEX` and `ENDM`, and after `ELSE` or `ENDIF` in a skipped
    branch, is dropped;
  - `ret:` is `ret`;
  - `RSSET` reads only a number;
  - `SAVEBIN` skips or saves nothing where its address or size is not a
    number or a name;
  - a structure's `db 1,` is two bytes;
  - `HEX 0ABh` is `0A 0B`;
  - a name's `$` is stripped with the characters before it, so `ab$c` is
    `ac`.

  The parser keeps dropped text as a new `IGNORED` node, and
  `Expander::warnings` reports the expander's warnings. `HEX` with a pair
  that does not start with a hex digit stays refused, because PasmoNext
  writes an uninitialised byte there.

## [0.3.15](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.14...lang198x-z80-asm-v0.3.15) - 2026-12-02

### Added

- **SjASMPlus's warnings for quoted literals.** Lowering a SjASMPlus line
  now reports the warnings SjASMPlus 1.24.0 gives for its quoted
  literals, in SjASMPlus's words: each unknown escape (`"\q"`), each empty
  literal (`db 1,""`) and, where it is read as a value, its conversion to
  0, and each value of more than four bytes it truncates
  (`x equ "abcde"`). They come through `Lowered::warnings`, and
  as the new `Warning` type in `Lowered::warned`.

### Fixed

- **`&&` and `||` under SjASMPlus read both sides,** as SjASMPlus does, so
  `0&&(1/0)` is refused for its division and `0&&undefined` for its name.
- **A SjASMPlus line ends at its first NUL byte.** `db 'A<NUL>B'` is an
  unterminated string and ` nop<NUL> garbage` is `nop`; a colon after the
  NUL still starts a new segment.
- **`ldi` and `ldd` under SjASMPlus read a register they have no fake for
  alone,** as the plain instruction, and go on after a comma:
  `ldd bc,de` is `ldd : ldd`. These lines were refused before.
- **A SjASMPlus value needed as the line is read,** such as a `DS` count,
  is refused with "Label not found: name" when a name has no value, not
  with PasmoNext's advice to define it above.

## [0.3.14](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.13...lang198x-z80-asm-v0.3.14) - 2026-12-02

### Added

- **SjASMPlus's instructions, fakes and repeats.** Under the SjASMPlus
  profile, an instruction repeats for each further operand, as SjASMPlus
  does: `sub b,c` is `sub b : sub c`, and `call z,1,2` is
  `call z,1 : call 2`. Fake instructions expand into the real ones
  SjASMPlus writes, such as `ld bc,de`, `ld hl,(ix+5)`, `ldi a,(hl)`,
  `add de,bc`, `sub hl,de` and `rl bc`. A lone operand to `add`, `adc` or
  `sbc` means `a,operand`. `sli` is `sll`, `ex af` is `ex af,af'`, and
  `xh` and `hx` are `ixh`. The undocumented `set 1,(ix+1),b` and
  `rl (ix+1),c` forms are supported. `(1+2)*3` is a value, `(ix-3+1)` is
  -2, and square brackets around a port are refused. 4,608 lines
  measured on SjASMPlus 1.24.0 hold it to this. On Asm198x's SjASMPlus
  gate it clears 21 named cases.

## [0.3.13](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.12...lang198x-z80-asm-v0.3.13) - 2026-12-02

### Added

- **SjASMPlus strings read as SjASMPlus reads them.** Under the SjASMPlus
  profile, a character outside ASCII is its UTF-8 bytes. Single-quoted
  strings take no escapes and write a doubled quote as one. Double-quoted
  strings take SjASMPlus's escapes and keep any other backslash as
  written, so `"\x41"` is four bytes. As a value, a string packs its bytes
  big-endian, keeping the last four, so `'ab'` is `$6162`, and `dw "ab"`
  writes that value. `db ""` is refused. 25 string expressions and 40
  data lines measured on SjASMPlus 1.24.0 hold it to this. On Asm198x's
  SjASMPlus gate it clears 134 named cases.

## [0.3.12](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.11...lang198x-z80-asm-v0.3.12) - 2026-12-02

### Added

- **SjASMPlus expressions have SjASMPlus's meaning.** Under the SjASMPlus
  profile, values are 32-bit and signed, and true is -1. `!` and `NOT` are
  logical, `>>` shifts arithmetically and `>>>` logically, and `==`, `^`,
  `<?` and `>?` lower. Dividing by zero and literals over 32 bits are
  refused. 89 expressions measured on SjASMPlus 1.24.0 hold the module to
  it. PasmoNext's lowering is unchanged. On Asm198x's SjASMPlus gate this
  clears 75 named cases.

## [0.3.11](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.10...lang198x-z80-asm-v0.3.11) - 2026-12-02

Under the SjASMPlus profile, a binary number written with `%` lowers to
its value again. `ld a,%10101010` at `$8000` used to lower to `ld a,0`,
with no error. This is the first fix of step 2 of the SjASMPlus plan.
Asm198x's gate found it. The plan also records where that gate starts:
3,278 cases checked, 1,761 named. PasmoNext's lowering is unchanged.

### Fixed

- **A `%` binary operand is its value, not `$`.** SjASMPlus's `%` starts a
  binary number only where an operand belongs, so the parser builds the
  literal from two tokens. Lowering read the first, `%`, and treated it as
  the current address. It now reads the whole literal, and any token it
  does not know is an error, not `$`
  ([#99](https://github.com/lang198x/z80-asm/pull/99)).

## [0.3.10](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.9...lang198x-z80-asm-v0.3.10) - 2026-12-01

The SjASMPlus runner now says where each line came from, as the
PasmoNext expander does: `Runner::locate` gives a span's file, line and
column, `Runner::calls` the macro calls and repeats running a line, and
`Runner::path` a file's name. Asm198x's SjASMPlus walk, the next part of
SjASMPlus's step 5, places its statements and error frames with them.
The plans also record step 5, including the freeze on Asm198x's old
SjASMPlus layer while the move is open. PasmoNext's tokens, trees and
diagnostics are unchanged.

### Added

- place the SjASMPlus runner's lines in their files

## [0.3.9](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.8...lang198x-z80-asm-v0.3.9) - 2026-12-01

SjASMPlus 1.24.0 becomes public. `Profile::SJASMPLUS_1_24_0` and
`Profile::with_zxnext` lex and parse SjASMPlus source, and
`expand::sjasmplus::Runner` runs its programs one pass at a time, with
its own `Host`, `Evaluated` and `Defines`. The profile is not yet
supported in the sense this crate uses: Asm198x's walk and byte gate for
it come next. `Expander`, `format` and `predefine` refuse it, and the
runner refuses any other profile, with the new
`ParseError::Unsupported`; `ParseError` was already `#[non_exhaustive]`,
so nothing breaks. Fuzzing the runner found a macro calling itself could
run out of memory, which is fixed. PasmoNext's tokens, trees and
diagnostics are unchanged.

### Added

- make the SjASMPlus 1.24.0 profile and runner public

### Fixed

- keep one scope of arguments when a SjASMPlus macro calls itself

## [0.3.8](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.7...lang198x-z80-asm-v0.3.8) - 2026-12-01

Two fixes to SjASMPlus preprocessing, each measured on SjASMPlus 1.24.0.
A dot repeater's copies now run where it stands: a copy that reads on,
such as `.2 IF 1`, takes the lines after it before the next copy runs,
where 0.3.7 refused every `IF` or `MACRO` in a copy. And `END` now ends
every open block, so the rest of a macro body after it runs as plain
lines, as in SjASMPlus. It all stays crate-private, so nothing new is
public. PasmoNext's tokens, trees and diagnostics are unchanged.

### Fixed

- end every open block at END, as SjASMPlus does
- run a dot repeater's copies where it stands, as SjASMPlus does

## [0.3.7](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.6...lang198x-z80-asm-v0.3.7) - 2026-11-30

The fifth part of SjASMPlus preprocessing: repeats, each rule measured on
SjASMPlus 1.24.0. `DUP`, `REPT` and `WHILE` read their bodies raw and run
them again with fresh substitution on each pass, with `DUP`'s index label
and `WHILE`'s limit. The dot repeater, `.3 nop`, runs too. The runner now
reads Asm198x's SjASMPlus verdict sources without refusing one or
reporting anything as unsupported. Whether its output matches SjASMPlus's
is for the listing check planned for step 4f, and Asm198x's byte gate, to
show. It all stays crate-private, so nothing new is public. PasmoNext's
tokens, trees and diagnostics are unchanged.

### Added

- run SjASMPlus repeats

## [0.3.6](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.5...lang198x-z80-asm-v0.3.6) - 2026-11-30

The fourth part of SjASMPlus preprocessing: macros and `DEFARRAY`, each
rule measured on SjASMPlus 1.24.0. Macros take positional or named
arguments, nested calls keep the outer arguments, and an argument traces
back through the parameter in the body to the call. The runner now reads
every macro in Asm198x's SjASMPlus verdict sources without refusing one;
whether its output matches SjASMPlus's is for the listing check planned
for step 4f, and Asm198x's byte gate, to show. It all stays
crate-private, so nothing new is public. PasmoNext's tokens, trees and
diagnostics are unchanged.

### Added

- run SjASMPlus macros and DEFARRAY

## [0.3.5](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.4...lang198x-z80-asm-v0.3.5) - 2026-11-30

The third part of SjASMPlus preprocessing: a runner that reads, substitutes
and parses each segment, runs the conditionals, `DEFINE`, `UNDEFINE`,
`INCLUDE` and `END`, and hands each line that assembles to a host. It
reads all 1,357 sources SjASMPlus 1.24.0 accepts in Asm198x's verdict
corpus without refusing one; whether its output matches SjASMPlus's is
for Asm198x's byte gate to show. It stays crate-private until macros and
repeats run too,
so nothing new is public. It needs `lang198x-syntax` 0.1.5, whose
`Provenance::sites` fix the chained substitution passes rely on.
PasmoNext's tokens, trees and diagnostics are unchanged.

### Added

- run SjASMPlus programs a segment at a time, with conditionals

## [0.3.4](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.3...lang198x-z80-asm-v0.3.4) - 2026-11-30

The second part of SjASMPlus preprocessing: textual substitution of
defines and macro arguments, measured case by case on SjASMPlus 1.24.0.
Each pass that changes a line becomes its own expansion, so a value inside
a value traces through every step. It stays crate-private until the runner
uses it, so nothing new is public. PasmoNext's tokens, trees and
diagnostics are unchanged.

### Added

- substitute SjASMPlus defines and macro arguments as text

## [0.3.3](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.2...lang198x-z80-asm-v0.3.3) - 2026-11-30

The first part of SjASMPlus preprocessing: a reader that splits source into
the segments SjASMPlus runs one at a time, and opens each `INCLUDE` as it
runs, with SjASMPlus 1.24.0's search order and nesting limit. It stays
crate-private until the runner uses it, so nothing new is public. Two
SjASMPlus parsing fixes come with it. PasmoNext's tokens, trees and
diagnostics are unchanged.

### Added

- read SjASMPlus source into segments and open includes as they run

### Fixed

- let a SjASMPlus colon or comment end an unprotected string after a backslash
- read a SjASMPlus label after a line continuation

## [0.3.2](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.1...lang198x-z80-asm-v0.3.2) - 2026-11-30

The SjASMPlus profile now reads all 1,357 sources that SjASMPlus 1.24.0
accepts in Asm198x's verdict corpus without a diagnostic. Before this
release, macro headers with parameters, `ABYTE`, `DG` and structure
instances in braces produced errors. The profile is still crate-private, so
the one change users can see is a new node kind, `STRUCT_INSTANCE`.
PasmoNext's tokens, trees and diagnostics are unchanged.

### Fixed

- parse SjASMPlus's macro headers, ABYTE, DG and structure instances

## [0.3.1](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.3.0...lang198x-z80-asm-v0.3.1) - 2026-11-30

The SjASMPlus profile can now parse, not only lex: its vocabulary, labels,
colon-separated statements and expressions, each measured on SjASMPlus
1.24.0. The profile stays crate-private until preprocessing runs it, so
what users see is small: `Line::statements()` lists every statement on a
line, and the tree has three new node kinds, `MEM_READ`, `TEMP_LABEL_REF`
and `PAGE_EXPR`, which SjASMPlus source produces. PasmoNext's tokens, trees
and diagnostics are unchanged.

### Added

- read SjASMPlus's expressions
- read SjASMPlus's labels and colon-separated statements
- give the SjASMPlus profile its instructions, registers and directives
- lex SjASMPlus's line continuations, lone carriage returns and unprotected strings

## [0.3.0](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.7...lang198x-z80-asm-v0.3.0) - 2026-11-30

The `ir` feature now lowers to `asm198x-ir` 0.1, its first release from its
own repository, [`asm198x/ir`](https://github.com/asm198x/ir). The contract is
unchanged from 0.0.78, so code using the `ir` feature needs only its own
`asm198x-ir` requirement moved to `0.1`. Mixing this release with an
`asm198x-ir` 0.0.x in one build gives two incompatible copies of its types,
which is why the version is 0.3. Without the `ir` feature, nothing changes.

It also carries the first part of SjASMPlus support, a lexer profile that is
not public yet. PasmoNext's tokens, trees and diagnostics are unchanged.

### Added

- *(ir)* [**breaking**] lower to asm198x-ir 0.1
- lex SjASMPlus 1.24.0 source under a crate-private profile

## [0.2.7](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.6...lang198x-z80-asm-v0.2.7) - 2026-11-30

Macro expansion does less work per line, with the same results. Each
expanded line used to be lexed twice, the second time only to find the
lexer's diagnostics and drop them again. Text full of characters PasmoNext
rejects, such as NUL bytes passed through a self-calling macro, now expands
in about 40% less time. Loading a program no longer slows quadratically when
it has many lexer errors.

### Fixed

- lex each expanded line once, and split load-time diagnostics in linear time

## [0.2.6](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.5...lang198x-z80-asm-v0.2.6) - 2026-11-05

Two fixes found by fuzzing and by Asm198x's pattern-library measurements.
An instruction or directive followed by a colon, such as `halt:`, is now the
statement and an error at the colon, as in PasmoNext 0.1.3, instead of a
label that silently assembled nothing. `ret:`, which PasmoNext assembles only
because its `ret` ignores any one word after it, is rejected with the rest.
Expansion no longer slows quadratically when one line carries many lexer
errors, which made long self-calling macros time out.

### Fixed

- never read an instruction or directive with a colon as a label
- keep macro expansion linear when a line has many lexer errors

## [0.2.5](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.4...lang198x-z80-asm-v0.2.5) - 2026-10-26

A formatter for PasmoNext source, `format(text, profile)`. It never adds,
removes or reorders lines: a label moves to column 1, a statement to column 9
and a trailing comment to column 33, each kept exactly as written, and
comment-only lines, unreadable lines and macro bodies are kept as written.
PasmoNext 0.1.3 assembled the Spectrum curriculum and every recorded verdict
source to the same bytes and symbols before and after formatting.

### Added

- lay out PasmoNext source without changing what it says

## [0.2.4](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.3...lang198x-z80-asm-v0.2.4) - 2026-10-26

What Asm198x needs to make this front end its default for PasmoNext while
keeping its diagnostics contract. `Call::defined` gives a macro call's `MACRO`
line, and `Expander::diagnostic_calls` gives the calls running when each
diagnostic was reported. An unknown word is now an "unknown instruction", text
after `INCBIN`'s file name says it takes only a file name, and the nesting
limit names the macro that hit it. `DEFS` lowers to the bytes it writes, so a
debugger maps them to the line as it does for `DEFB`.

### Added

- say where macros were defined, and the calls running each problem

### Fixed

- drop a deep chain of running calls one link at a time

## [0.2.3](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.2...lang198x-z80-asm-v0.2.3) - 2026-10-25

Text after `ELSE`, `ENDIF` and `ENDM` is now rejected. PasmoNext 0.1.3 rejects
it after an `ELSE` or `ENDIF` that it runs, which the expander used to accept.
Where PasmoNext reaches one of these lines while skipping, and after any
`ENDM`, it drops the text instead, which is one of its bugs, so the expander
rejects that too. The new `Quirk::LooksLikeAnAddress` gives PasmoNext's
documented "looks like a non existent instruction" warning for a byte value
written in parentheses, such as `ld b,(12h)`, wherever PasmoNext gives it.

### Fixed

- reject text after ELSE, ENDIF and ENDM, and warn as PasmoNext does about (n)

## [0.2.2](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.1...lang198x-z80-asm-v0.2.2) - 2026-10-25

The rest of PasmoNext 0.1.3's directives, and two more of its options, each
measured on PasmoNext. Structures, `RB`, `RW`, `RSSET`, `STACK`, `SETBANK` and
`SAVEBIN` lower to a `Definition` for the assembler to give values, since those
depend on earlier lines. `.WARNING` and `MESSAGE` lower to a `Message`, `??`
reads a name's bank through `Known::bank`, and `.ERROR` and `HEX` lower
directly. `Profile::with_brackets_only` is `--bracket` and
`Profile::with_8080_warnings` is `--w8080`.

Where PasmoNext has an obvious bug, the bug is fixed rather than copied. Some
examples: its reserve counter is never reset between passes, `HEX` takes text
that isn't hex, `SAVEBIN` drops what follows its size, and `--w8080` warns
about the 8080's own `OUT (n),A`.

### Added

- read PasmoNext's --bracket and --w8080 options
- read the Next's ?? name, SETBANK and SAVEBIN
- read PasmoNext's .ERROR, .WARNING, MESSAGE and HEX
- read PasmoNext's structures, RB, RW, RSSET and STACK

## [0.2.1](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.2.0...lang198x-z80-asm-v0.2.1) - 2026-10-25

PasmoNext's options that change what source means: `--nocase` is
`Profile::with_names_in_any_case`, `--equ` texts are read by `predefine`, and
`Host::macro_defined` lets an assembler keep `--alocal`'s scope. Names now
ignore any `$` in them, as PasmoNext's manual says; PasmoNext 0.1.3 itself
reads `ab$c` as `ac`, which is a bug and is not copied.

### Added

- read names in any case, ignore $ in them, and read --equ texts

## [0.2.0](https://github.com/lang198x/z80-asm/compare/lang198x-z80-asm-v0.1.0...lang198x-z80-asm-v0.2.0) - 2026-10-25

PasmoNext's obvious bugs are now fixed rather than copied, under 198x's
[decision on reference bugs](https://github.com/stevehill1981/198x/blob/main/decisions/reference-bugs-are-fixed-not-copied.md).
Source it miscompiles, such as `sbc hl,1234h`, `ld h,ixh` or `ret a`, is
rejected with a message saying what PasmoNext 0.1.3 assembles. The Next's
`push nn` is written high byte first, as the CPU reads it. `Quirk` loses the
five variants that described those bugs. `LOCAL`, `PROC`, `ENDP` and `PUBLIC`
now lower to a `Scope` for the assembler to keep.

### Added

- report LOCAL, PROC, ENDP and PUBLIC as scope changes for the assembler

### Fixed

- [**breaking**] reject PasmoNext's miscompiles and write the Next's push nn high byte first

## [0.1.0](https://github.com/lang198x/z80-asm/releases/tag/lang198x-z80-asm-v0.1.0) - 2026-10-23

The first release: a lossless parser for PasmoNext 0.1.3, the Z80 assembler
the 198x curriculum builds with, and the first profile of the Z80 assembler
family. Asm198x's PasmoNext walk drives it, and through that walk it
assembles all 391 curriculum programs to PasmoNext's bytes.

### Added

- `lex` and `parse`, with `Profile::PASMONEXT_0_1_3`: a lossless tree from
  `lang198x-syntax`, so joining its tokens gives back the source exactly.
  Parsing never fails; broken source becomes `ERROR` nodes and diagnostics.
  Every lexical and syntax rule was measured by running PasmoNext.
- `ast`: typed views of lines, labels, statements, operands and expressions.
- `expand`: `Program::load` splices in `INCLUDE`d files, and `Expander` runs
  macros, `REPT`, `IRP`, `IF`/`ELSE`/`ENDIF` and `END` the way PasmoNext does,
  one line at a time, for a `Host` that evaluates conditions and counts.
  `Expander::locate` and `Expander::calls` give each line's file, line and
  column, and the macro calls and repeats around it.
- `lower`, behind the `ir` feature: `lower::line` turns a line into
  `asm198x-ir` statements, and `lower::expression` an expression. Expressions
  keep PasmoNext's 16-bit arithmetic. Instructions follow PasmoNext on all
  280,371 lines of a sweep of its mnemonics, including its quirks, which are
  named in `lower::Quirk` for tools that port source to other assemblers.
  Directives: `ORG`, `EQU`, `DEFL`, `DEFB`/`DB`/`DEFM`, `DEFW`/`DW`,
  `DEFS`/`DS`, `ALIGN`, `INCBIN` and `END`; the rest of PasmoNext's are
  reported as not lowered yet.
- `syntax`: a re-export of `lang198x-syntax`, the tree, spans and diagnostics
  the API is written in.
