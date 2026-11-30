# Plan: SjASMPlus step 4, preprocessing

**Status:** Agreed 2026-11-30. The run model, the design below and the pass
ownership in point 5 were all agreed with Steve that day.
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

## Design

The runner reads, substitutes and runs as SjASMPlus does, in this order.

1. **Reader.** It reads raw *segments*, not lines. A segment is a physical
   line split at each `:` outside strings and block comments, as
   `ReadBufLine` does, with the label's own colon left alone. Line
   continuation, lone `\r` and nesting block comments behave as step 2
   measured. `INCLUDE` re-enters the reader while it runs. A file is found in
   the including file's directory first, then in the search paths, through a
   loader the caller gives. Includes nest at most 20 deep.
2. **Substitution.** Defines and macro arguments are substituted as text,
   following `ReplaceDefineInternal`:
   - every identifier is a candidate, including parts of a name split at `_`
     and text straight after a digit;
   - strings and comments are never touched;
   - substitution stops after `define`-type keywords;
   - `DEFARRAY` items, `__COUNTER__` and `__LINE__` are handled;
   - the text is rescanned up to 31 times.

   Each substituted segment is an expansion with `Expanded` provenance. Its
   pieces trace back to the define's value or the call's argument.
3. **Parsing.** Each segment is parsed with the SjASMPlus profile and handed
   to the host as an `ActiveLine`. Lexical and syntax problems count only on
   segments that run.
4. **Control.**
   - `IF`, `IFN`, `IFDEF`, `IFNDEF`, `IFUSED`, `IFNUSED`, `ELSEIF`, `ELSE`
     and `ENDIF` follow `ReadFile` and `SkipFile`, scanning the raw segment.
   - A macro's body is collected as raw segments up to the first `endm`, and
     its arguments are scoped dynamically.
   - `DUP`, `REPT` and `WHILE` are collected raw, then replayed, with
     nesting re-collected on each iteration.
   - `END` stops files, includes and repeats, but not the rest of the
     current macro body.
   - `LUA` blocks are skipped whole and reported as unsupported until step 6.
5. **Host.** A SjASMPlus host evaluates conditions and counts, says whether
   a label is used, and sets a `DUP` index label. Labels, layout and passes
   stay with the host. The trait is a new one beside PasmoNext's `Host`,
   which does not change. **Agreed:** the runner is single-pass, and
   Asm198x's walk makes one for each of SjASMPlus's three passes, carrying
   labels between them.

## What 4a measured

The reader is a port of `ReadBufLine`, `OpenFile`, `IncludeFile`,
`GetInputFile` and `GetDelimitedStringEx`, checked against SjASMPlus 1.24.0:

| Source | SjASMPlus 1.24.0 |
|---|---|
| a chain of 20 includes below the root, then 21 | the 21st is refused: *Over 20 files nested* |
| `"a.asm"` with `a.asm` beside the root and in `-Ip1 -Ip2` | the one beside the root |
| `<a.asm>`, and `"only.asm"` in both paths | `p2`'s: the paths are searched from the last to the first, and `< >` skips the includer's directory |
| `<a.asm>` with `--inc`, which empties the paths | still the one beside the root: the includer's directory is the fallback |
| `sub/inc.asm` holding `include "a.asm"` | `sub/a.asm`: names are relative to the including file |
| `a.asm`, `'a.asm'`, `"a"..".asm"`, `"sub/"..<a.asm>` | all accepted; `..` joins parts |
| `"a"".asm"` | `a`, then *Unexpected: ".asm"* |
| `""`, `"sub/"`, nothing | *[INCLUDE] empty filename* |
| `"sub\a.asm"` | `sub/a.asm`, with a warning |
| ` include "a.asm" : db 2 : db 3` | `01 02 03`: the line carries on after the file |
| an included ` db 1 /* open`, then ` db 2 */ db 3` | `01 03`: a block comment left open stays open |
| ` include "a.asm" /* open` | *Internal error 'block comment'* |
| `\` alone, then `lbl: nop : dw lbl` | `00 00 00`: lines join before the label is read |

Comparing the reader's splits with the parser's statement colons, over
random text, found two parser bugs, fixed in 4a: a label after a line
continuation, and a `\` that hid a stop in an unprotected string, as in
`db"a\:b"`.

Every other difference is a source SjASMPlus refuses. They come from
SjASMPlus reading a line twice, once in the reader and once in the parser,
which the lexer cannot copy with one pass. For example, ` db"a ":nop` is
refused because the reader takes the second `"` as opening a string that
hides the colon. A stray `*/`, a colon straight after `>`, `lbl+:` and
`1.x:` are the others. Lexing each segment on its own, as 4c does, settles
them: where the reader splits inside what the lexer took as one token, the
segment ends there; and 4c reports any statement colon left inside a
segment, since the reader would have split there.

## Pull requests

- **4a. Reader**: segments, colons, comments, continuation and runtime
  includes. **Done 2026-11-30** (#78).
- **4b. Substitution**: defines, arrays, the counters, and macro arguments
  as text.
- **4c. Runner and conditionals**: the segment loop, the `IF` family,
  `END`, and problems counted only on segments that run. A statement colon
  inside a segment is reported, as above.
- **4d. Macros**: definition, calls, argument forms (`<...>`, quotes,
  named) and dynamic scope.
- **4e. Repeats**: `DUP`, `REPT` and `WHILE`, with the index label and the
  iteration guard.
- **4f. Public**: `Profile::SJASMPLUS_1_24_0` and `with_zxnext` become
  public. The fuzz targets run both profiles, and the corpus check this
  plan describes becomes a standing test. A replay of Asm198x's verdict
  sources proves every accepted source parses and runs.

Each is verified by unit tests of measured cases, citing the probe or the
source line, and by PasmoNext's unchanged corpus.
