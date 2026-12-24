# Plan: SjASMPlus step 5, lowering and the walk

**Status:** Agreed 2026-12-01 with Steve: the freeze, and measuring
first.
**Parent:** step 5 of [the SjASMPlus profile plan](2026-10-26-sjasmplus-profile.md).

Step 4 made SjASMPlus's profile and runner public (0.3.9) and showed the
runner hands over the lines SjASMPlus runs. Step 5 makes those lines
assemble: z80-asm lowers them to `asm198x-ir` as SjASMPlus 1.24.0 means
them, and Asm198x runs SjASMPlus's passes over them in a walk beside
PasmoNext's, as [`decisions/pasmonext-walk.md`](https://github.com/asm198x/asm198x/blob/main/decisions/pasmonext-walk.md)
does for PasmoNext.

## Agreed 2026-12-01: the old layer is frozen

The 198x family's assembly source layer decision, *The assembly source layer moves to Lang198x* (private)
runs old and new paths side by side and gives the old reader no new parity
fixes while a move is open. From the start of step 5, SjASMPlus parity work
goes into this path; Asm198x's `dialects/sjasmplus.rs` and the shared Z80
core take only fixes for bugs that affect learners.

Three fixes landed in the old layer before the freeze, and their cases join
the walk's measured set: asm198x `e822e0e0` (#1120, empty-string warnings
quoted as SjASMPlus quotes them), `fa4e59f0` (#1119, `DEFL` and `=`), and
`4cc22336` (#1118, the value kept after truncation). Two open issues move
here: asm198x#857 and #715, warnings on quoted literals in every expression
context, not only data, with a probe measured on SjASMPlus 1.24.0.

## What there is to move

Measured from Asm198x on 2026-12-01:

- **Code.** `dialects/sjasmplus.rs` (about 2,360 lines of code), the
  SjASMPlus passes in `dialects/z80.rs` (about 2,000 of its 5,500), and
  `z80/lua.rs`, `sjasmplus_lua.rs`, `scopes.rs`, `sjasm_symbols.rs`,
  `nex.rs` and `tape.rs`. PasmoNext's walk, for scale, is about 1,370.
- **IR only SjASMPlus emits:** `Device`, `DeviceSlot`, `DevicePage`,
  `SaveRaw`, `SaveTape`, `SaveNex`, `SaveCpr`, `SymbolMap` and
  `StructSymbol`, with the dialect policies `fixed_rebinds_assignment` and
  `org_moves_output = false`.
- **Directives lowered today:** data (`DB` to `DZ`, `DC`, `DH`, `DG`,
  `ABYTE`s), `DS`/`BLOCK`, `ORG`, `ALIGN`, `EQU`, `DEFL`, `=`, `END`,
  `MODULE`, `STRUCT` and instances, `DEVICE`, `SLOT`, `PAGE`, `SAVEBIN`,
  `SAVETAP`, `SAVECPR`, `SAVENEX`, `CSPECTMAP`, `LABELSLIST`, `ASSERT`,
  `DISPLAY`, `INCBIN`, `OPT` (`--syntax=abfw`, `--zxnext`), fake
  instructions, and Lua behind the `lua` feature. Refused by name today:
  `DISP`/`PHASE`, `OUTPUT`, `MMU`, most of the `SAVE` family, `EXPORT`,
  `ENCODING`, `TEXTAREA` and others; the runner already does `UNDEFINE`,
  `WHILE`, `IFUSED` and `DEFARRAY`, which the old layer refuses.
- **The gate's material.** 1,379 SjASMPlus verdicts (829 form, 200 fuzz,
  189 probe, 161 curriculum digests), 14 `sjasmplus_*` integration suites
  with 13 recorded fixtures (2.7 MB), `differential.rs` and
  `curriculum.rs` with the tool installed, and the records the walk must
  keep: `forward-conditions-and-passes.md` (exactly three passes, the same
  two warnings), `sjasmplus-save-family.md`, `sjasmplus-lua.md`,
  `multi-artifact-output.md`, `booted-ram-belongs-to-device.md` and
  `docs/sjasmplus-device-model.md`.

## The split

- **z80-asm, behind `ir`:** lowering for SjASMPlus. Instructions share the
  existing lowering, which already reads the profile's grammar, plus
  SjASMPlus's fake instructions and `sli`. Expressions get SjASMPlus's
  meaning: 32-bit values, its operators and their truth value. Directives
  get a SjASMPlus table, each lowering to the IR operation the old layer
  uses, or to a `Definition` or `Scope` the walk gives values, as
  PasmoNext's structures do.
- **Asm198x:** `dialects/sjasmplus_walk.rs`. Each pass makes a runner with
  that pass's `Defines`, answers its `Host` from the walk's symbols, lowers
  each line, and sizes it with `engine::next_pc`. Three passes, seeded as
  the decision says. Lua runs here, as now, with the runner's `LUA` blocks
  handed to it.

## Steps

Agreed 2026-12-01: the gate comes first, so each step after it is
measured by how much of the named list it clears.

1. **The walk and its gate, on what lowers today** (Asm198x). The
   dependency on `lang198x-z80-asm` 0.3.10, whose runner says where
   in the source each line it hands over came from, the walk behind a hidden
   `assemble_sjasmplus_lang198x`, and a gate test that replays every
   SjASMPlus verdict and the integration fixtures through it. Differences
   are named, each with the step that covers it, and the list may only
   shrink. Recorded at the start, so every later step shows what it fixed;
   see [the measured start](#measured-start-2026-12-02).
2. **Expressions and instructions** (z80-asm, then Asm198x takes the
   release). SjASMPlus's values and operators, fake instructions, `OPT
   --syntax`, and the quoted-literal warnings of #857 and #715.
3. **Data, symbols and layout.** Data directives, `DS`, `ORG`, `ALIGN`,
   `EQU`, `DEFL`, `=`, `END`, `MODULE` and `@`, structures and instances.
   The three passes and their two warnings live in the walk.
4. **The device and output.** `DEVICE`, `SLOT`, `PAGE`, the `SAVE` words
   the old layer supports, `CSPECTMAP`, `LABELSLIST`, `DISPLAY` and
   `INCBIN`. (`ASSERT` moved to 3a, where the data fixtures need it.)
5. **Lua,** through the runner's blocks and Asm198x's sandbox.
6. **The switch,** once the named list is empty: the walk becomes the
   default for `sjasmplus` and `z80n` in the library, CLI and web shell;
   `fmt` and `convert` move onto Lang198x's tree; the old layer and the
   shared Z80 core are deleted.

## Step 2 in detail

Agreed 2026-12-02: SjASMPlus's meaning gets its own module,
`lower/sjasmplus/`, rather than one lowering steered by a table in the
profile. Each tool's measured meaning stays separate and readable, and an
exact PasmoNext quirk cannot leak into SjASMPlus or the other way. The
shared entry points hand a SjASMPlus profile's work to it; instruction
lowering stays shared. The authority is `measured_sjasmplus.rs`, written
by `scripts/measure-sjasmplus-expressions.py` from SjASMPlus 1.24.0 itself.

Each part is a z80-asm release that Asm198x then takes, shrinking the
gate's list:

- **2a, values and operators.** 32-bit signed values, true as -1, logical
  `!` and `NOT`, arithmetic and logical shifts with the count modulo 32,
  `==`, `^`, `>>>`, `<?` and `>?`, division and modulo by zero refused, and
  literals refused above 32 bits.
- **2b, strings and characters.** Multi-character constants, UTF-8 bytes,
  and escapes kept as SjASMPlus keeps them, in expressions and in data.
- **2c, instructions.** Fake instructions, `sli`, and the operand forms
  SjASMPlus accepts that PasmoNext does not.
- **2d, when a value is needed.** Where SjASMPlus reads a value as it reads
  the line and where it waits, and the rest of the named list, including
  the quoted-literal warnings of #857 and #715.

### 2d in detail

Measured on SjASMPlus 1.24.0, 2026-12-02. The gate names 18 cases for
step 2; all are in reach of this part.

- **`&&` and `||` read both sides** (12 cases). `0&&(1/0)` is refused
  for its division, and `0&&undefined` for its name. The IR's `LogAnd`
  and `LogOr` stop early, so each becomes `And` or `Or` of the two sides'
  truths, as the old layer does.
- **A NUL ends the line** (1 case). `ReadBufLine` in `sjio.cpp` copies a
  segment whole, NUL and all, finding colons and block comments as usual,
  except that a NUL ends a quoted string where it stands. Everything after
  reads the line as a C string, so it stops at the first NUL: `db 'A\0B'`
  is an unterminated string, ` nop\0 garbage` is `nop`, and ` nop\0 : db 5`
  is still two segments. The reader's quote scan stops at a NUL, and the
  line it builds is cut there. One difference stays: a `/*` before a NUL
  whose `*/` is after it leaves SjASMPlus's second comment tracker open to
  the end of the file, which nothing here models.
- **A value needed now reads a name not defined yet as 0 before the last
  pass** (5 cases, in Asm198x). The walk's `read` does this already; its
  `Known::value`, which the `DS` count goes through, does not, so pass 1
  refuses the line. Under SjASMPlus, the refusal on the last pass says
  "Label not found", as SjASMPlus does.
- **The quoted-literal warnings,** carried as quirks on the lowered line.
  Each piece of text runs to the end of the line's code, without its
  comment, as SjASMPlus prints it:
  - `empty string: <rest>` for each empty literal, in data or a value;
  - `Empty string literal converted to value 0!: <rest>` too, where the
    empty literal is a value (`dw ""`, `ld a,""`, `x equ ""`), not a `db`
    item;
  - `String literal truncated to 0x<hex>: <literal>` where a value has
    more than four bytes, with the kept value in upper-case hex;
  - `Unknown escape: <rest>` for each unknown escape in double quotes,
    from its backslash.

  A literal is data where `bytes()` takes it as data: the start of a `DB`,
  `DEFB` or `DEFM` operand, other than a one-byte literal. Conditions and
  repeat counts the runner evaluates give no warnings yet; nor does the
  value-truncated warning (`value 0x615C71 is truncated to 16bit value`),
  which is not about literals and belongs with step 3's data.
- **`ldi` and `ldd` read a register they have no fake for alone** (decided
  2026-12-02). `OpCode_LDD`'s `default:` branch assembles the plain
  instruction for such a register and the loop goes on after a comma, so
  `ldd bc,de` is `ldd : ldd`. Step 2c refused the 65 measured lines as a
  slip; they are SjASMPlus's behaviour, not a bug that changes what the
  code does, so lowering matches them.

### 2e, values out of range

Asm198x's `a1dff7d9` added 6,008 mutant verdicts on 2026-12-02. 32 of
them reach the gate, so step 2's list is open again: 30 cases name step 2
and two name step 3. Measured on SjASMPlus 1.24.0 and read in `reader.cpp`
and `z80.cpp`. The umbrella's
reference behaviour decision, *Reference assemblers' behaviour is copied, bugs included* (private)
applies: lowering does what SjASMPlus does, with its warnings.

- **A value too wide is cut down, with a warning.** `check8` accepts
  -256 to 255, `check16` -65536 to 65535 and `check24` ±16,777,215,
  silently. Past that, the value keeps its low bits and SjASMPlus warns
  `value 0x<hex> is truncated to <n>bit value: 0x<hex>`, with the value
  in upper-case hex as a 32-bit number, so -257 is `0xFFFFFEFF`. So
  `add hl,-32769` (Z80N) is `ED 34 FF 7F` with no warning, and
  `add hl,65536` is `ED 34 00 00` with one. Asm198x's engine holds a
  byte to -128..255 and an instruction's word to -32768..65535, refusing
  a word outside that, so the SjASMPlus walk needs SjASMPlus's ranges.
  The same checks serve data, in 3a.
- **A bit number, `rst` address and `im` mode are read as a byte first.**
  The value is cut to 8 bits, with the warning, and only then checked:
  `bit 256,e` is `bit 0,e` (`CB 43`), `rst 264` is `rst 8`, `im 258` is
  `im 2`, but `bit 264,e` warns and is still refused. This holds for
  names defined further on, too.
- **`test`, `nextreg` and `push nn` (Z80N) take any expression.** PasmoNext
  wants a number or a name first; SjASMPlus does not, so `test -1` is
  `ED 27 FF` and `nextreg -1,a` is `ED 92 FF`. Only `nextreg`'s register
  must be known as the line is read.
- **`add`, `adc` and `sbc` start over after each instruction.** Each takes
  two operands when the first is `a` or a register pair, and one
  otherwise: `add hl,bc,hl,de` is two `add hl`s, `add hl,a,b,c` is
  `add hl,a : add a,b : add a,c` (`ED 31 80 81`), and `add hl,bc,de` is
  refused, because `add a,de` is.
- **A bare `mirror` is `mirror a`** (`ED 24`), and `mirror de` is
  refused.
- **An indexed shift or `res`/`set` copies only into a register.**
  `srl (ix+5),(ix+5)` and `rl (ix+5),5` are refused, as `Illegal
  destination register`.

### Step 3 in detail

Measured on SjASMPlus 1.24.0 on 2026-12-02, after `a1dff7d9`. The gate
names 1,345 cases for step 3. SjASMPlus's directives get their own table,
`lower/sjasmplus/directive.rs`, for the reason step 2 gave its expressions
one: PasmoNext's table in `lower/directive.rs` now serves SjASMPlus too,
so a PasmoNext rule reaches SjASMPlus. `ALIGN` needs an operand there, and
`STRUCT` reads PasmoNext's structures. The new table starts with
everything SjASMPlus lines pass through today, so nothing that matches now
stops matching. Each part is a z80-asm release that Asm198x then takes.

- **3a, data** (1,279 cases; `DD` alone is 1,170). `DB`, `DEFB`, `DM`,
  `DEFM`, `BYTE`; `DW`, `DEFW`, `WORD`; `DD`, `DEFD`, `DWORD`; `D24`;
  `DC`, which sets bit 7 of each string's last byte; `DZ`, which ends the
  line's bytes with a 0; `ABYTE`, `ABYTEC` and `ABYTEZ`, which add their
  first value to each byte; `DH`, hex digits in a string; `DG`, a bit
  pattern in a string; `DS`, `DEFS` and `BLOCK`; and each of these with a
  leading dot. Values are cut to their width with 2e's warnings: `db 256`
  warns and writes 0.
- **3b, origin, alignment and options** (5 cases). `ORG` and `.ORG`;
  `EQU` and `.EQU`; `ALIGN`, whose modulus defaults to 4 and which skips
  without a fill byte (a raw file holds zeros there); and `OPT`, at
  least `--syntax=abfw`, which the old layer lowers.
- **3c, names** (30 cases). `MODULE` and `ENDMODULE` with `@` for a global
  name; a local `.name` under the last plain label, in macros and
  conditionals too; temporary numeric labels; any word in column 0 is a
  label, so `nop` there is one and `.end` there is a local label; and the
  label on a fake instruction binds to its first instruction.
- **3d, structures** (28 cases). SjASMPlus's `STRUCT` is not
  PasmoNext's: members have default values, an instance writes bytes and
  takes initialisers (over several lines, nested, or without braces),
  structures embed others and flatten their member paths. A structure's
  size and member names may be used above it, as any label may; an
  instance may not.
- **3e, the passes** (3 cases). Division by zero is done (2026-12-03):
  SjASMPlus's `ParseExpMul` makes it 0 and `Error`'s default reports it
  only on the last pass. Asm198x's walk does that for the values it
  reads; lowering does it for values needed now, such as `DISPLAY`'s,
  asking the new `Known::last_pass`. Originally: The `forward-equ` cases `pair_cycle` and
  `division`, and `local_pc` once 3c lands: what SjASMPlus does with a
  value that settles only on a later pass, under
  `forward-conditions-and-passes.md`.

### 3a in detail

Measured on SjASMPlus 1.24.0, 2026-12-03, and read in `GetBytes`,
`GetBits` and `GetBytesHexaText` in `reader.cpp` and the `dir` routines in
`directives.cpp`. `lower/sjasmplus/directive.rs` is SjASMPlus's table; it
hands `EQU`, `DEFL`, `ORG`, `ALIGN`, `INCBIN`, `END`, `STRUCT`, `ENDS` and
`SAVEBIN` to PasmoNext's table by name until 3b, 3d and step 4 give them
their own rules, and everything else is not lowered yet.

- **A value goes on whole,** so the assembler cuts it with `check8`'s,
  `check16`'s or `check24`'s warning once it is known. That holds for
  instruction operands too: the shared lowering kept a SjASMPlus byte's low
  bits first, as PasmoNext does silently, so no byte was ever warned of.
  Two places check one value and write another, so lowering cuts and warns
  there itself: `ABYTE` checks its offset and each value but writes their
  sum, and `BLOCK` checks its fill once but writes it many times.
- **Strings.** A string standing alone is its bytes; a one-byte string
  followed by more is a value (`db "a"+1`), and a longer one followed by
  more is refused. `DC` sets bit 7 of each string's last byte, but a single
  character in apostrophes is not a string to it. `DZ` ends the line with a
  0, and an empty line of bytes is "no arguments".
- **`ABYTE`'s offset** is as long an expression as reads: `abyte 1 -1` is
  the offset 0 with no bytes, refused.
- **`BLOCK`, `DS` and `DEFS`:** a count needed now, then bytes as `DB`
  reads them, the last filling the rest; bytes past the count are dropped
  with SjASMPlus's `init data for block truncated` warning.
- **`DH` and `DG`** take quoted or unquoted text, a pair of hex digits or
  eight bit characters a byte. At most 128 bytes or values to a line.
- **`ASSERT`** joins 3a: 883 of the data fixtures' cases check their bytes
  with it. One value, checked on the last pass, with anything after a comma
  skipped; it fails with the text after the keyword, as SjASMPlus quotes it.

Not yet: `DG`'s two warnings, which SjASMPlus gives once a pass and once a
run, and so need state no single line has; and a negative `BLOCK`, which
moves the address back with a warning, refused as not lowered yet until
3b's layout. With 3a, the gate's list falls from 1,502 to 191, with no case
newly differing: 65 for step 3 and 126 for step 4, of which `DISPLAY` is
117. One step-3 case is `MOD`, an expression operator step 2 missed.

### 3b in detail

Measured on SjASMPlus 1.24.0, 2026-12-03, and read in `dirORG` and
`dirALIGN`.

- **`ORG`** takes one address, needed as the line is read, and refuses
  anything after it. The line's label is defined first, at the address
  before: `x org 7` after `org 5` gives `x` 5, where PasmoNext gives 7.
- **`EQU`** defines its label's name once; **`DEFL`** and **`=`** again on
  each line. Each needs a name and one value; `.=` is not a directive.
- **`ALIGN`** takes a power of two from 1 to 32768, 4 if none is given, and
  a fill byte from 0 to 255; both may be names defined further on. Without
  a fill, SjASMPlus skips the bytes, which the assembler's gap fill
  writes, zeros in a raw file. The line's label is at the address before
  the padding.
- Each with a leading dot too.

**`OPT` moves to 3c.** `--syntax` changes how the lines after it are read:
the argument delimiter (`a`), memory brackets (`b`, `B`), fakes (`f`, `F`),
case (`i`), `M` for `(hl)`, and define substitution (`s`). That is state
the runner carries from line to line, as 3c's naming context is. 3b clears
four of the gate's cases, with none newly differing.

### 3c, agreed design

Agreed 2026-12-03 with Steve: SjASMPlus's naming lives in z80-asm, so a
language server gets it as Asm198x does. Read in `ValidateLabel` and
`SearchLabel` in `tables.cpp`.

- **The runner hands each line its naming context:** the module, the last
  plain label (`vorlab`, module included), and the chain of macro
  instances it is inside. It sees every line in order, macros and
  conditions included, so it is the one place that state is right.
- **Lowering writes every name a line defines fully qualified,** as
  SjASMPlus builds it: `Module.name`; `.local` under the last plain label
  or, inside a macro, its instance (`instance>name`); `@name` global; `!`
  leaves the last label alone; `@.` escapes the macro.
- **Lowering resolves each reference** by SjASMPlus's search: a local in a
  macro tries each instance outward, then the last label; a plain name in
  a module tries `Module.name`, then `name`. It takes the first candidate
  `Known` says is defined, preferring one with a value, as SjASMPlus
  prefers a defined entry over an undefined one.
- **The walk is unchanged:** it stores the names lowering gives. Its
  `Known` must say a name is defined when SjASMPlus's table would hold it
  defined at that point: in this pass above the line, or from an earlier
  pass.

Temporary labels (`1`, `1b`, `1f`) number their definitions in the runner
the same way, and lowering turns each reference into the definition it
reaches.

#### 3c steps

Each step is measured on SjASMPlus 1.24.0 and verified by unit tests here
and by the gate in Asm198x, whose list may only shrink.

1. **The naming context.** The runner keeps the module (`MODULE`,
   `ENDMODULE`, `ENDMOD`, each with a leading dot too, nested by joining
   with dots), the last plain label (`_` or `Module._` after each module
   change, as `InitVorlab` sets it) and each macro call's instance, a
   number counted from 0 each pass with the outer instance after a dot
   (`3.1`). Each line it hands over carries the context in force once its
   own label is defined, since the rest of the line reads it so.
2. **Definitions.** Every label is qualified by `ValidateLabel`'s rules,
   `EQU` and `DEFL` names too, and each plain one, not starting `!`, moves
   the last label on.
3. **References.** A name in an expression resolves through a hook on
   `Known` that, under SjASMPlus, runs `SearchLabel`'s order and asks
   `Known` which candidate is defined; PasmoNext keeps names as written.
   Expression lowering takes `Known` for this.
4. **Words as names.** In column 0, any word is a label, `nop`, `end` and
   `db` included, and `.end` is a local; in an expression, such a name is
   a value.
5. **Temporary labels.** `1`, `1:` and `12` define; `1b`, `1B`, `1f` and
   `1F` after `jr`, `djnz`, `jp` and `call` refer back or on.
6. **`OPT`.** `--syntax` options change how the lines after them are read,
   carried by the runner like the naming context.

Steps 1 to 5 landed together, measured 2026-12-03. Two choices made along
the way: a temporary label is kept as `N:k`, the `k`th definition of `N`
this pass, a name no source can write; and a temporary reference is read
where it is a jump's whole operand, the only place the measured cases
use one, since reading it inside a larger expression needs a new `Expr`
variant, a breaking change. Conditions the runner evaluates still read
names as written. In Asm198x's gate, 32 cases clear with none newly
differing, leaving 159: 33 for step 3, 28 of them structures, and 126 for
step 4.

### `DISPLAY`, from step 4

Brought forward on 2026-12-03, because 117 of the gate's 159 cases wait
on it. Read in `dirDISPLAY`: strings and values separated by commas, each
value printed as the option before it asks (`/H` hex, the default, `/D`,
`/A`, `/B` or `/C`; `/L` and `/T` ignored), the option then back to hex.
SjASMPlus prints on its last pass only, so the values are read as the
line is, through `Known`, and the line becomes a note: `Diagnose` with
severity `Note`. The text stops at its first NUL, and an empty one prints
nothing. In the gate, 118 cases clear with none newly differing, leaving
41; Asm198x's display-format test holds the notes to SjASMPlus's output.

### 3d, agreed design

Agreed 2026-12-03 with Steve: structures live in z80-asm, as 3c's names
do.

- **The runner records each structure** as it reads `STRUCT` to `ENDS`,
  as it records macros: its members, their offsets and defaults, and the
  structures it embeds.
- ~~**The host carries the table from pass to pass**~~, so an instance
  may use a structure defined further down. Dropped while building, as
  the premise was wrong: SjASMPlus empties its structure table before
  each pass (`StructureTable.ReInit()` in `InitPass`), and 1.24.0 refuses
  `a S` above `STRUCT S` with "Unrecognized instruction: S" in every
  pass. The probe "STRUCT is referenced before its definition" uses the
  structure's size, `db Foo`, which is a label and reaches forward as
  labels do. So each runner's table lasts its pass, and no API carries
  it.
- **Lowering expands an instance** into its bytes, defaults or
  initialisers, and the labels for its members, `hit.x` and the rest,
  named as 3c names them.
- **The walk stores** the names and bytes it is given.

### 3d, as built

Measured on SjASMPlus 1.24.0, 2026-12-03, and read in `dirSTRUCT`,
`ParseStructLine`, `ParseStructMember` and `CStructure` (`parser.cpp`,
`directives.cpp`, `tables.cpp`).

- **The runner reads the body itself.** Every line up to the first that
  starts with `ENDS` (after blanks and an optional `.`) is a member, with
  defines substituted and nothing run: an `IF` there is
  "[STRUCT] Unexpected". Each default is evaluated through the host as
  the line is read, so `$` is the address at the definition and a later
  `EQU` reaches it on the next pass. A refused `STRUCT` line (a bad name,
  an offset that does not parse) leaves its body to run as ordinary
  lines, so its `ENDS` is "[ENDS] End structure without structure".
- **`ENDS` is handed over** with the structure, and lowering defines its
  name as its size and each member label as its offset. The `STRUCT`
  line and its members are not handed over.
- **An instance** finds its structure as `CStructureTable::zoek` does,
  before its label is defined, so `x .S` looks under the label before
  `x`. Lowering writes each member's default or initialiser, and labels
  `x` and `x.member` at their addresses; `x S = address` labels without
  writing. The initialiser walk follows `emitmembs` and, for a structure
  embedded in a definition, `CopyMembers`, which differ only in when a
  comma after `}` is passed over.
- **The parser** reads `=` after an instance's name as a token, and the
  runner tells it each structure's full name and `@` name, so `m.S` and
  `@m.S` parse as instances.

Not yet: a `TEXT` member's bytes, in its definition or an initialiser,
are refused as unsupported; the warnings for a cut default or a
misaligned instance are not given; and a default reads names as written,
as runner-evaluated conditions do. The gate's 28 structure cases all
match.

3a and 3b follow step 2's agreed shape; 3c's and 3d's designs are above.

### `OPT`, agreed scope

Agreed 2026-12-03 with Steve: a bounded cut. Measured on SjASMPlus
1.24.0 and read in `dirOPT` and `COptionsParser::parseSyntaxValue`.

- **The runner runs `OPT`** and carries its state from line to line, as
  it carries the naming context; lowering reads it from the line. Each
  pass starts from the defaults. `push`, `pop` and `reset` keep a stack
  (`pop` with nothing pushed warns); the listing commands change no
  bytes. A word that is no command is refused, as is an option or
  `--syntax` letter SjASMPlus does not know.
- **Honoured:** `--syntax` letters `a` (`,,` separates repeated
  instructions, and `and a,b` becomes `and b`), `b` and `B` (memory
  brackets: with `B`, `(1)` is a value and only `[1]` is memory), `f`
  (fakes warn), `F` and `--nofakes` (fakes refused: "Fake instructions
  are not enabled"), `M` (`m` is `(hl)`), and `--reversepop`.
- **Since added:** every option below. `-W` and `i` came last, on
  24 December 2026.
- **Refused as not supported yet, when this was written:** `i` (case-insensitive mnemonics,
  which the parser would need), `s` (whole-word define substitution, in
  the runner's substitution), `w`, `--dirbol`, `--zxnext` (a CPU change
  mid-file) and `-W` warning switches.
- **`w` moved to refused while building.** It makes every warning an
  error, so it can only be honoured once this path gives every warning
  SjASMPlus gives. Some are known missing: a structure default cut to
  its width, a structure instance that breaks its `ALIGN`, and `OPT pop`
  with nothing pushed; there may be others. Honouring `w` before then
  would accept programs SjASMPlus refuses. The `--syntax=abfw` probe
  stays listed until it can be.

### Step 4, agreed design

Agreed 2026-12-03 with Steve.

- **Lowering produces the operations Asm198x's engine already runs** for
  the old layer: `Device(DeviceSpec)`, `DeviceSlot`, `DevicePage` and the
  `Save*` family. Device memory, paging and the file writers stay in
  Asm198x, as artifacts are its job.
- **SjASMPlus's device table lives in z80-asm's SjASMPlus lowering**, read
  from 1.24.0's `devices.cpp`: the ZX Spectrum 48 to 8192, the Next (224
  pages of 8K in 8 slots), `NOSLOT64K` (32 pages of 64K in one slot) and
  the Amstrad CPC 464, 6128 and Plus. Asm198x's copy goes with the old
  layer at step 6.
- **The gate comes first:** `DEVICE`, `SLOT`, `PAGE` and `INCBIN`'s own
  rules, which clear 7 of the gate's last 8 cases. Then the `SAVE` family,
  each measured on 1.24.0, with `sjasmplus-savenex.json` added to the gate
  once NEX files are compared.

Facts the first cut follows, from 1.24.0's `directives.cpp` and
`sjio.cpp`:

- `DEVICE name[, ramtop]`: `NONE` is no device; RAMTOP must be $5D00 to
  $FFFF, or -1; an unknown name is "[DEVICE] Invalid parameter".
  `DEVICE ZXSPECTRUMNEXT` turns on the Next's instructions by itself.
  `DEFDEVICE`, which defines a device, was not in the first cut. Built
  2026-12-24: it runs in the first pass only, so the host hands its
  devices to the passes after.
- `SLOT n` takes a slot number or a slot's exact start address; `SLOT`
  and `PAGE` without a device warn and do nothing.
- `INCBIN "file"[, offset[, length]]`: a negative offset counts from the
  file's end, a negative length leaves that many bytes off the end, and
  an offset or length past the file is "file too short".
- Not in the first cut: `MMU`, `ORG address, page`, `DEFDEVICE`.

The `SAVE` family, built 2026-12-03: the words the old layer writes,
each read as 1.24.0 reads it. `SAVEBIN "file",start[,length]` (start 0
to $FFFF, length not negative), `SAVETAP` in its `CODE` and `BASIC`
five-value form, `SAVECPR "file"[,size]` (1 to 32 pages, 32 by default,
on the Amstrad Plus only), `SAVENEX` `OPEN`, `CORE`, `AUTO` and `CLOSE`,
`CSPECTMAP "file"` and `LABELSLIST "file"[,virtual]`, each needing a
device; `SLDOPT COMMENT`, `SWAPON` and `SWAPOFF` change only SjASMPlus's
SLD file, which Asm198x does not write. Not yet: `SAVETAP` of
the whole machine (its other blocks and `EMPTYTAP` came on 2026-12-24), the other `SAVENEX` commands, `CSPECTMAP` without a name, and the other
`SAVE` words (`SAVESNA`, `SAVETRD`, `SAVE3DOS` and the rest). The 70
cases of `sjasmplus-savenex.json`, recorded on 1.21.0, were run again on
1.24.0 and gave the same exits and the same files.

### Warnings, `OPT w`, and what the audit found

Asked for 2026-12-03 by Steve: the `--syntax=abfw` probe is to be covered,
so `w` is to be honoured. `w` makes every warning an error, so this path
must first give every warning SjASMPlus 1.24.0 gives for anything it
accepts.

An audit of every `Warning` and `WarningById` site in 1.24.0's source,
each measured on SjASMPlus and on this path, found:

- **26 warnings this path does not give** for source it accepts. Most
  likely in real programs: `[fileorg]` (an `ORG` after bytes have gone to
  the output), "Label has different value in pass 3" and its temporary
  label form, `[opkeyword]` (a label named `low`, `and` and the like), and
  `[fwdref]` (a label not yet defined in `IF` or `WHILE`). The rest are in
  the runner (`ENDMODULE` missing, `UNDEFINE` of an unknown name, an empty
  macro argument, `SLDOPT` swaps unpaired, `OPT pop` with nothing pushed,
  `DEVICE` RAMTOP repeats) and in structures (a cut default, a misaligned
  instance, a designed address without a label).
- **Over-warning:** a `; <id>-ok` comment suppresses an ID warning in
  SjASMPlus, and this path ignores it.
- **Verdict mismatches, not about warnings:** source SjASMPlus accepts and
  this path refused. `out (c),0` (fixed, #137); `ORG` outside 0 to $FFFF
  (fixed, #138); an address running on past $FFFF, which SjASMPlus keeps
  counting (to $10000 and beyond) where the walk wraps it, Asm198x's to
  fix; and expression primaries step 2 left out.

Expression primaries, measured: `ABS` and `NOREL` parse but lowering
refuses them; `U16`, `SIZEOF`, `PAIR`, `EXIST`, `?name` and numbers with a
fractional part (`1.5` is 1, warned of as `[decimaln]`) are not read;
`{address}` memory reads and the `$$` page forms are read only in device
mode. `SIZEOF` of a plain label is the distance to the next label.

Order: the mismatches first, each with a verdict probe in Asm198x's
corpus so the gate holds it; then `-ok` suppression; then the missing
warnings, by where each is found (lowering, runner, walk); then `w`
itself, which clears the last gate case.

The first batch, the word operators, measured on 1.24.0 and its
`parser.cpp`:

- An operator word counts only where `cmphstr` lets it end: at a blank,
  a comment or the line's end, or at `(` after a prefix word. `low-5` is
  the label `low` minus 5; `8 mod(3)` is refused. PasmoNext reads its
  words anywhere, so this is a grammar flag.
- `ABS` is C's `abs` on 32 bits, so `abs $80000000` is itself; `U16`
  keeps the low 16 bits; `NOREL` takes a primary only, so `norel -5` is
  the label `norel` minus 5, and changes nothing without relocation,
  which this path does not lower.
- `PAIR(hi,lo)` is `hi<<8|lo`, each warned of by `check8`; with no `(`
  after it, SjASMPlus refuses the line rather than read a label.
- `EXIST name` and `EXIST(name)` are -1 for a label defined here or in an
  earlier pass. Without a name or `(` after it, `exist` is a label.
- `?name` reads `name`, with the deprecation warning quoting the line's
  code from the `?`.

Left for later, each needing more than lowering sees: `SIZEOF`, whose
size for a plain label the label table tracks to the next label, `ORG`
or module boundary; `{address}` and the `$$` page forms, which read the
device's memory and pages; and fractional numbers, a lexer change in
their own pull request.

Warnings the runner finds, which lowering never sees, go through
`Runner::take_warnings`: each with the place it was given, or none for one
about the whole source, such as a module left open. `Warning` moved out of
the `ir` feature for it, and is re-exported where it was. Asm198x's walk
takes them after each line and records them in the last pass, as it does
lowering's.

`OPT --syntax=w` is read once the warnings are in: the runner keeps it
with the other syntax options, and `ActiveLine::warnings_are_errors` and
`Runner::warnings_are_errors` say when it is on. Asm198x turns each
warning given while it is on into a refusal with the warning's text, as
SjASMPlus does; `-ok` still silences one first. Left unmeasured or not
given, and so a `w` program SjASMPlus refuses that this path may accept:
the drive-letter warning for an input file named like `c:x.bin`, which
only Windows reads as a drive, and the warnings of forms this path still
refuses, such as `SIZEOF`, `DISP` and `MMU`.

### The gate is empty, 2026-12-04

With `w` honoured (lang198x-z80-asm 0.3.37, and Asm198x's walk taking
each warning up), every SjASMPlus verdict and fixture case the gate
replays matches on the Lang198x path: 3,787 checked, none differing, the
list of differences empty. The new path is still not the default; that
is step 6. Still to come before it, beside step 5's Lua:

- the forms this path refuses as not yet that SjASMPlus accepts, such as
  `SIZEOF`, `{address}`, the `$$` page forms, `DISP`, `MMU`, the `SAVENEX`
  commands past `CLOSE`, and a temporary label referenced in an `IF`;
- the warnings named above as not given, such as the drive-letter one;
- the frozen layer's gaps, recorded against asm198x/asm198x#1208, which
  close when the switch is made.

### An `ORG` jump warns only with `--raw`, 2026-12-04

Measured on SjASMPlus 1.24.0: `ORG does not pad output file` is given
only while an output file is open, `--raw` or `OUTPUT`, and only once
bytes have gone into it. `sjasmplus prog.asm`, with neither, gives no
warning, so under `OPT --syntax=w` it accepts a program with several
`ORG`s that `--raw` refuses. Asm198x's walk now gives the warning only
when the caller asks for `--raw` output; the gate asks, because its
verdicts were recorded with `--raw`.

For step 6: the `asm198x` command writes a `.bin` by default. Whether
that file counts as `--raw`, or only an explicit flag does, is decided
with the switch.

### Step 5, agreed design: Lua runs synchronously, 2026-12-04

SjASMPlus runs a `LUA` block in the middle of its pass. `_pc("nop")`
assembles that line at once, so a later `_c("$")` in the same block sees
the address move. The old layer matches this, and so must the new path.
Agreed: the block runs synchronously, line by line, as SjASMPlus does.
Reporting its effects after the whole block was rejected, because `$`
and labels read after a `_pc` would be stale.

- **z80-asm stays Lua-free.** The runner reads `LUA [PASS1|PASS2|PASS3|
  ALLPASS]` up to `ENDLUA` without substituting defines, and
  `INCLUDELUA` through its loader in pass 1. It hands the host the
  body, the pass it runs in and where it came from, as a line of its
  own kind. It keeps the `luamc` warning for a block that gives machine
  code outside `ALLPASS`, silenced by `luamc-ok` on either line.
- **The runner gains small, additive calls for the host** while it runs
  the block: run one line of source now, `_pc` and `_pl` alike, so the
  host pulls the line's expansion through `next_line` and applies it
  before Lua goes on; read a define; set one (`Runner::define` exists).
  A line from Lua that would open a block, such as `MACRO`, `DUP`, `IF`
  or `LUA`, is refused as not yet until it is measured.
- **Asm198x owns the sandbox and the API.** The walk runs the block in
  `sjasmplus_lua`'s sandbox, with the old layer's limits: memory and
  instruction caps, no IO, no binary chunks, `sj.shellexec` refused.
  The `sj.*` and `zx.*` calls the old layer supports keep their
  behaviour, now against the walk's symbols, output and device. Without
  Asm198x's `lua` feature, a `LUA` line is refused, as today.
- **The gate holds it.** The old layer's Lua tests and every committed
  verdict with Lua must match on the new path before the switch.

### Step 5, the runner's half, as built

- `Host::runs_lua`, off by default, makes the runner hand a `LUA` block
  over as an `ActiveLine` whose `lua()` is a `LuaBlock`: its passes, its
  script and where its `LUA` and `ENDLUA` lines are.
- A script is read in whole lines, as SjASMPlus 1.24.0 reads it: a `;`,
  `:`, `//` or `/*` in it is Lua's. Measured, that holds in a file, a
  macro and a `DUP`. A macro or repeat body was split at colons when it
  was stored, so its physical lines are read again from their file.
- `Runner::inject` runs one line at once, and `next_line` returns `None`
  when it is done. A line that opens a block it does not close is
  refused, as `_pc("if 1")` is.
- `define_text`, `argument_text` and `set_define` serve `sj.get_define`
  and `sj.insert_define`.
- `Warning::LuaMachineCode` is the `luamc` warning, which the host gives,
  as only it knows whether the block wrote machine code.
- `INCLUDELUA`, added on 2026-12-23, is a block too, that runs in pass 1
  only: `LuaBlock::path` names its file. Measured, the file is found as
  `INCLUDE` finds one, anything after its name is ignored, and it never
  gives the `luamc` warning.
- `Runner::calculate`, `label_value` and `name_label` serve `sj.calc`,
  `sj.get_label` and `sj.insert_label`, reading names as a line there does.
- `Known::most_bytes` lets the host refuse an over-long `BLOCK` before its
  bytes are made. Without it, `_pc("ds 1000000000")` filled gigabytes
  before the sandbox could count them.
- The 15 Lua verdicts were re-recorded on 1.24.0 (asm198x/asm198x#1226),
  with the same bytes, so the walk's half is held to the pinned version.

### Step 5, the walk's half, as built, 2026-12-23

Asm198x's walk runs the blocks (`sjasmplus_walk/lua.rs`), and step 5 is
done. The gate had never replayed the 15 Lua verdicts, which are in a file of
their own; a build with the `lua` feature now does, and none of its 4,002
cases differ. A further 105 small programs were recorded from 1.24.0 with
their bytes, printed lines and warnings. All match but six:

- `sj.exit` is refused, as it would stop with part of the program written.
- `sj.calc` refuses text that is not one expression, where SjASMPlus reads
  what it can or gives 0, three cases.
- An error in a line a `PASS1` or `PASS2` block gives refuses the program,
  where SjASMPlus ignores errors before its last pass.
- `DEVICE ZXSPECTRUMNEXT` does not turn the Next's instructions on. This is
  not Lua's: the walk picks its CPU before it reads the source. It joins the
  forms to finish before step 6.

What is left before the switch is the list under *The gate is empty*, with
Lua taken off it and that last form added.

### What the switch would lose, 2026-12-23

Each form on that list, and the other words this path refuses, was run on
SjASMPlus 1.24.0, the old layer and this path: 43 programs. One worked on the
old layer and not here, `::` between statements. SjASMPlus reads `::` and
`:.:` as a line that does nothing, so the runner now skips them, and 50
programs that use them agree with 1.24.0.

Neither path assembles `SIZEOF` of a plain label, `{address}`, the `$$` page
forms, `DISP`, `MMU` or the `SAVENEX` commands past `CLOSE`, and neither turns
the Next's instructions on for `DEVICE ZXSPECTRUMNEXT`. Making this path the
default loses none of them. They are new features, which can come after it.

`::` was not the only loss, though. Asm198x's whole test suite, run with this
path as the default on 2026-12-23, found more that the 43 programs had missed:

- Not lowered: `.END`, a negative `DS` or `BLOCK`, `OPT --zxnext`,
  `CSPECTMAP` with no name, and the Next's `MUL`, `BREAK` and `EXIT`. `EXA`,
  `EXD` and `INF`, which the old layer lacked too, came with them.
- Too strict in the walk: a `DEFL` name made a label or `EQU`. `INCBIN` was
  looked for beside the root file, not the file that asks for it.
- Too lax: a number label given to `DEFL` or `EQU`, a `DEFL` of a name not
  defined yet, and `SLDOPT COMMENT` with no words.
- A false warning that `DC`, `DZ`, `DM` and `BYTE` truncate a long string.

Each now follows SjASMPlus 1.24.0, and `DEVICE ZXSPECTRUMNEXT` turns the
Next's instructions on. `nextreg` written above that `DEVICE` still differs:
SjASMPlus accepts it from its second pass on, and this path refuses it in the
first.

### Step 6, the switch, 2026-12-23

Asm198x reads SjASMPlus source through this path by default from 0.0.101.
The recorded verdicts and the course programs all agreed, and a real game,
SpecNext Invaders, still did not assemble: under `OPT --syntax=b` this path
refused `ld b,(COUNT-1)*2`, and it wrote structure names in symbol maps as
constants. Asm198x's ecosystem check caught it.

The check to run before a change like this is SjASMPlus's own `tests` folder,
574 programs. Asm198x's release before the switch gives SjASMPlus's result on
334 of them, the switch on 387 and lost none, and `DISP` brings it to 393.
`OUTPUT` is the largest part of the rest: 83 programs stop there first, then
`RELOCATE_START` with 16 and `MMU` with 13.

### `DISP` and the `$$` forms, as built, 2026-12-23

`DISP address` makes `PseudoPc(Some(address))` and `ENT` makes `PseudoPc(None)`.
A second `DISP` inside a block warns and does nothing. The page in
`DISP address,page` is `Lowered::displaced_page`. An `ORG` in a block moves
its address and not where the bytes go, so the host closes and reopens the
block. The address goes back to 0 past `$FFFF`, with or without a device.

`$$` forms are fixed as the line is read. The host answers `Known::place`, and
keeps for each label the page of its value, where bytes were going when it was
defined, and that place's page. With no device a label's page is `$7F00`, and
a value outside the device's 64K is in page `$7F80`.

Still to come: `{address}`, which needs the bytes written so far; `__FILE__`
in the main file, which Asm198x gives as `<source>`.

## Measured start, 2026-12-02

The gate (`crates/asm198x/tests/sjasmplus_lang198x.rs` in Asm198x) checks
3,278 cases on the new path: 1,240 verdicts and 2,038 cases from twelve of
the `sjasmplus_*` fixtures. 1,761 differ, and its list names each one:

| Step | Named |
|---|---|
| 2 expressions and instructions | 313 |
| 3 data, symbols and layout | 1,289 |
| 4 device and output | 159 |

By source: 98 of the 189 probes, 6 of the 22 curriculum programs, and
1,657 fixture cases. Every form and fuzz verdict (829 and 200) already
matches. The step is guessed from the words of each difference and may be
moved by hand; recording again keeps a step already given.

What the gate does not compare: messages, warnings and `DISPLAY` output;
`sjasmplus-savenex.json`, whose cases record NEX files, which step 4 adds;
programs that read other files, which fail on the new path today and are
named for step 4; and the 139 programs of Gloaming, The Long Night and
Shadowkeep, which are defunct, as the listing fixtures here leave them out.

Found while recording it:

- **All six curriculum differences are one bug.** Where an operand starts
  `%`, SjASMPlus's profile reads a binary number as two tokens, `%` and the
  digits. `lower/expr.rs` reads a literal's first token, finds `%`, and
  falls through to `_ => Ok(Ir::Pc)`, so `ld a,%10101010` at `$8000`
  assembles as `ld a,0`, with no error. Every differing program uses `%`
  literals and none of the 16 matching ones does; so did all 43 Shadowkeep
  programs before that course was left out. Step 2 fixes it, and
  turns the catch-all into an error, so an unknown literal token cannot
  become `$` again.
- **Eleven of the twelve fixtures were recorded with SjASMPlus 1.21.0**;
  only packed-single is 1.24.0's. Each case was run again on 1.24.0: 1,703
  of 1,707 answer the same. The four that do not are `define-numbers`
  cases 1.21.0 refused and 1.24.0 accepts (a longer `DEFINE` chain, and a
  digit separator beside a substituted name); the gate holds the walk to
  1.24.0's bytes for them. The old layer's suite still expects 1.21.0's
  refusals, which the freeze leaves as they are.
- **`reference-versions.md` needs no amendment.** It was superseded on
  2026-10-22 and is kept as history; its 1.21.0 was true when read. The
  current identity, in `ops/arbiter/identities`, is already 1.24.0.

Each step is verified by unit tests of measured cases in z80-asm, and by
the gate in Asm198x, which may only shrink its named list. The authority
is SjASMPlus 1.24.0, not the old layer: where they differ, the difference
is filed against Asm198x and not copied.
