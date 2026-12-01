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

The umbrella's [assembly source layer decision](https://github.com/stevehill1981/198x/blob/main/decisions/assembly-source-layer-moves-to-lang198x.md)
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
   dependency on `lang198x-z80-asm` 0.3.9, the walk behind a hidden
   `assemble_sjasmplus_lang198x`, and a gate test that replays every
   SjASMPlus verdict and the integration fixtures through it. Differences
   are named, each with the step that covers it, and the list may only
   shrink. Recorded at the start, so every later step shows what it fixed.
   Also amends `reference-versions.md`, which pins 1.21.0 where the
   verdicts are 1.24.0's.
2. **Expressions and instructions** (z80-asm, then Asm198x takes the
   release). SjASMPlus's values and operators, fake instructions, `OPT
   --syntax`, and the quoted-literal warnings of #857 and #715.
3. **Data, symbols and layout.** Data directives, `DS`, `ORG`, `ALIGN`,
   `EQU`, `DEFL`, `=`, `END`, `MODULE` and `@`, structures and instances.
   The three passes and their two warnings live in the walk.
4. **The device and output.** `DEVICE`, `SLOT`, `PAGE`, the `SAVE` words
   the old layer supports, `CSPECTMAP`, `LABELSLIST`, `ASSERT`, `DISPLAY`,
   `INCBIN`.
5. **Lua,** through the runner's blocks and Asm198x's sandbox.
6. **The switch,** once the named list is empty: the walk becomes the
   default for `sjasmplus` and `z80n` in the library, CLI and web shell;
   `fmt` and `convert` move onto Lang198x's tree; the old layer and the
   shared Z80 core are deleted.

Each step is verified by unit tests of measured cases in z80-asm, and by
the gate in Asm198x, which may only shrink its named list. The authority
is SjASMPlus 1.24.0, not the old layer: where they differ, the difference
is filed against Asm198x and not copied.
