# Plan: SjASMPlus step 4, preprocessing

**Status:** Started 2026-11-30. One decision is agreed; the detailed design is
still to come.
**Parent:** step 4 of [the SjASMPlus profile plan](2026-10-26-sjasmplus-profile.md).

## Agreed 2026-11-30: a second run model in this crate

SjASMPlus's preprocessing does not fit the PasmoNext expander, though the
parser fits both. Steve chose a second run model in this crate. It keeps the
one parser, tree, `Program`, `Host` and provenance, and adds a SjASMPlus runner
that works on raw text split at colons. The runner substitutes textually, then
parses each resulting statement with the SjASMPlus profile, and a host can
create it once per pass. The PasmoNext expander stays as it is. This amends the
parent plan's "all under the expander PasmoNext already uses".

These SjASMPlus 1.24.0 rules decided it. Each comes from its source at
`v1.24.0`, and each was probed on the tool:

- **Substitution is textual and repeated.** `DEFINE` values and macro
  arguments are substituted over raw text, again and again, up to 31 times
  (`ReplaceDefineInternal`, parser.cpp:481-684).
  - Substitution reaches labels, mnemonics, and parts of a name split at
    `_`: `pre_lab` becomes `xy_lab`.
  - It reaches text right after a digit: `DEFINE x10 5` turns `0x10` into
    `05`.
  - It never touches strings.
  - It stops after `define`, `undefine`, `defarray`, `ifdef`, `ifndef` or
    `macro` on a line.
- **Macro bodies are collected as raw text.** A body ends at the first line
  that starts with `endm` or `.endm`; nesting isn't counted
  (`ReadFileToCStringsList`, sjio.cpp:1399).
  - A labelled `x ENDM` doesn't end the body.
  - Defining a macro twice leaves the second body to run as ordinary code.
  - Arguments are scoped dynamically: an inner macro can read the outer
    macro's parameters.
  - `<...>` groups an argument, and named arguments (`m b=2,a=1`) are
    accepted.
- **`DUP` and `WHILE` bodies are collected raw, then replayed.**
  - Nested repeats are collected again on each outer iteration.
  - Defines are substituted on each replay. `WHILE` freezes the defines in its
    own condition but reads labels afresh each time.
  - A `DUP`'s second operand is a `DEFL` label used as the index.
- **`IF` scans raw text.**
  - `ReadFile` recognises `ELSE`, `ELSEIF` and `ENDIF` before applying block
    comments.
  - `SkipFile` doesn't track block comments.
  - Lexical problems count only on lines that run.
- **`INCLUDE` re-enters the reader while it runs.** It searches the including
  file's directory first, then the `-I` paths. Includes nest at most 20 deep.
  An `IF` cannot cross a file boundary.
- **`END` stops files, includes and `DUP`s,** but not the rest of the current
  macro body.
- **There are three passes.** Each one reruns all preprocessing. Labels
  persist between passes, so `IF`, `DUP` and `WHILE` can see labels defined
  later, and `IFUSED` can see uses that come later.

## Before this step: parser fixes found on real programs

Steps 2 and 3 were measured on short cases. Asm198x's SjASMPlus verdict corpus
was then parsed with the profile. All 161 curriculum programs, all 826
instruction forms and all 200 fuzz programs gave no false errors. Eleven of the
170 accepted probes did, in four places. A 3e pull request fixed them first, and since then all 1,357
accepted sources parse with no diagnostics:

1. **Macro headers.** In `MACRO name p1, p2`, a space separates the name from
   its parameters (`dirMACRO`, `CMacroTable::Add`).
2. **`ABYTE`, `ABYTEC` and `ABYTEZ`.** An offset comes first, then the data
   after a space: `abyte 4 1,2`.
3. **`DG` and `DEFG`.** Bit graphics are raw text: `dg #-#-#-#-`.
4. **Structure instances.** `label NAME` and ` NAME { ... }` create an
   instance. The name can be any word, even a register, such as `H`. The
   `{ }` initialiser may span lines and nest (`CStructure::CopyMembers`,
   tables.cpp:1182).
