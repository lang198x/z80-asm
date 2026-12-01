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

## What 4b measured

Substitution is a port of `ReplaceDefine`, `ReplaceDefineInternal`,
`GrowSubId` and `CDefineTable::Get`. Before it runs, each segment becomes
the line `ReadBufLine` builds: continuations dropped, the indentation and
`>` before a marked label dropped, a space before a segment that follows a
colon, and the colon kept before a size tag. Measured on SjASMPlus 1.24.0,
with `X` defined as 5 unless shown:

| Source | SjASMPlus 1.24.0 |
|---|---|
| `X_lbl:`, `db X_1` | `5_lbl`, `5_1`: a name splits where an underscore run starts or ends |
| `db a_X` with `_X` defined | unchanged: a part starting with `_` counts only at the name's start |
| `db A_B` with `A` and `A_B` defined | `1_B`: runs are tried from the first part |
| `db X.y`, `db 1X` | `X.y` is one name; `1X` reads as `15` |
| `db "X", X`, `db 1 ; X` | `58 05`, `01`: strings are kept, comments dropped |
| `db X/*c*/X` | `db 5 5`: a closed block comment leaves a space |
| `db X /* open`, then `*/ db 6` | `06`: the second pass reads the whole line inside the comment |
| `/* open` in a skipped `IF 0`, then `ENDIF`, `db 1`, `*/ db 2` | `01`, then `*/ db 2` refused: comments are counted only on lines that are substituted, and the `ENDIF` still ended the `IF` (4c) |
| `A` as `B`, `B` as `3`; and as each other | `03`; *Unable to finish substitutions* after 31 passes |
| `DEFINE Y X`, `.define Y X`, `Define Z X` | `Y` keeps `X`; mixed case is no directive, so `Z` gets 5 |
| `IFDEF;X` | a bare `IFDEF` |
| `__COUNTER__` three times, then again | `0, 1, 2`, then `3` |
| `DEFINE X __COUNTER__`, then `db X, X` | `00 01`: read when used, not when defined |
| `arr[1]`, `arr[#]`, `arr[ 2 ]`, `arr[later]` | items, the size, and the text left alone until `later` has a value |
| `arr[3]` of 3, `arr` alone | *index not in 0..<Size-1> range*, *[ARRAY] Expression error* |
| `X _ Y`, `X _ Y _ Z`, `a[1] _ Y`, `db _ X` | `56`, `123`, `23`, `db5`: a `_` between blanks glues |
| `X _Y`, `X_ Y`, `1 _ 2` | no glue |
| a line of 2045 characters, and 2046 | accepted; *Line too long* |
| ten defines that each double the line | *line too long after macro expansion* at 2048 |

Each pass that changes the line is added to the provenance as an
expansion, and the next pass copies from it. A value inside a value
therefore traces through every step, as PasmoNext's expansions do: with `A`
as `B` and `B` as `3`, the `3` was expanded where `B` stood, which was
expanded where `A` was written. Steve chose this over keeping only the
outermost call site. For the chain to reach back past a define, 4c stores a
define's value as text copied from the registered line that defined it.

A name made of many parts is tried run by run, as SjASMPlus does. Runs
longer than any defined name are not looked up, which keeps a define that
doubles itself to the 31-pass limit to about a second in a debug build.

## What 4c measured

The runner follows `dirIfInternal`, `ReadFile`, `SkipFile`, `dirDEFINE`,
`dirUNDEFINE`, `dirINCLUDE` and `dirEND`. Measured on SjASMPlus 1.24.0:

| Source | SjASMPlus 1.24.0 |
|---|---|
| `IF`/`ELSE`, `IFN`, an `ELSEIF` chain | the first true branch runs |
| `ELSEIF )(` after a true branch | not read; when it is read, refused, and no later branch runs |
| `lbl: ENDIF` in a branch that runs | refused as an ENDIF with no IF: the word must start the line |
| `lbl: ENDIF` in a skipped branch | ends the block: a label is skipped first |
| `ENDIF`, `.endif` or `IF` in column 0 of a skipped branch | not seen: the word reads as that label |
| `EndIf` | no word, in either kind of branch |
| `ENDIF;c` | seen: a comment may follow straight away |
| `IF 1 : db 1 : ELSE : db 2 : ENDIF` | `01` |
| two `ELSE`s; no `ENDIF`; `ENDIF` alone | refused |
| `ENDIF junk` | refused; text after `IF`, `ELSE` or `ELSEIF` is ignored |
| `END` inside an `IF`, or in an included file | stops everything, with no complaint about the open block |
| `END` in a macro, inside an `IF 1` with an `ELSE`, or before `IF 0` | every open block ends, in every macro level, and a later `IF` opens none: the rest of the body runs as plain lines, so `db 3` after the `ELSE` runs, the `IF 0` branch runs, and each `ELSE` and `ENDIF` is refused (measured while fixing the dot repeater, after 4e) |
| `IFDEF __COUNTER__`, `IFDEF X junk` | defined; the text after the name is ignored |
| `x: IF 1` | `x` is defined before the condition is read |
| an `ENDIF` inside `LUA` ... `ENDLUA` in a skipped branch | not seen |
| `DEFINE X 1` twice | refused, but the value is replaced; `DEFINE+` replaces quietly |
| `DEFINE X 1   ; c`, `DEFINE X  1`, `DEFINE X` | trailing spaces trimmed only with a comment; one blank skipped; an empty value |
| `UNDEFINE *`, `UNDEFINE Y`, `UNDEFINE X junk` | all removed; a warning; refused |
| `__SJASMPLUS__`, `__VERSION__`, `__FILE__` | `0x00011800`, `"1.24.0"`, the bare file name |
| a structure instance whose `{` stays open | the next lines are read on until it closes |

The runner also reports a statement colon inside a segment, as 4a planned.
`MACRO`, the repeats, `DEFARRAY` and Lua are reported as unsupported, with
their bodies skipped, until 4d and 4e. Over Asm198x's 1,376 SjASMPlus
verdict sources, the runner refuses none of the 1,357 that SjASMPlus
accepts: 826 instruction forms, 200 generated programs, 170 probes and 161
curriculum programs. What remains unsupported is in 22 probes: 23 macros,
22 macro calls and 6 repeats. No curriculum program uses them.

That shows the runner reads every accepted source without refusing,
crashing or stalling. It does not show the output is right. The check ran
with a stand-in host that gives every label the value 0, so 17 of the
corpus's 33 conditions, all in 8 probes, took whichever branch 0 chooses;
no curriculum program has a conditional. And it did not compare the lines
handed over, or any bytes, with SjASMPlus's. That proof is Asm198x's byte
gate, run against SjASMPlus's recorded verdicts.

Chaining substitution passes found a bug in `lang198x-syntax`:
`Provenance::sites` lost a span's place when it followed a copy of several
pieces. It is fixed in `lang198x-syntax` 0.1.5.

## What 4d measured

Macros follow `dirMACRO`, `CMacroTable::Add`, `CMacroTable::Emit`,
`ReadFileToCStringsList` and `GetMacroArgumentValue`, and `DEFARRAY`
follows `dirDEFARRAY`. Measured on SjASMPlus 1.24.0:

| Source | SjASMPlus 1.24.0 |
|---|---|
| `m MACRO a,b`, ` MACRO m a, b` | a macro is named by its label or the word after `MACRO` |
| a bad or taken name, `MACRO m+1` | refused before the body is read, so the body runs and its `ENDM` is refused |
| `.endm`, `ENDM` in column 0, `x: ENDM` | the first two end the body; `x: ENDM` is part of it |
| `ENDM junk`, no `ENDM`, `ENDM` alone | refused |
| an `ENDM` in a file the body includes | not the end: a body is read from its own file |
| `m b=2, a=1`; `m 1, b=2`; `m a=1, b==2` | named in any order; mixed is refused; `b==2` is no name |
| `m 1,2` to `m a`; `m 1` to `m a,b`; `m 1,,3` | too many and too few are refused; two commas end the arguments |
| `m 1, ,3`, `m ,2` | empty arguments |
| `<1,2>`, `<1!>2>`, `"x,y"`, `'a'',b'`, `1'000` | one argument each: angle brackets go, `!>` is `>`, quotes stay, an apostrophe between digits groups them |
| `<"x>y">`, `<1` | the first `>` ends the brackets, even in quotes; an open one fails |
| `inner` called from `outer 7` uses `x` | `07`: an inner call keeps the outer arguments; from outside, `x` stays |
| an `INCLUDE` in a body | the included file sees the arguments |
| `END` in a body | the rest of the body runs; nothing after the call does |
| `db __LINE__` in a body | the line the body was written on |
| a `MACRO` inside a running body | refused |
| `nop MACRO`, then `nop` and `@nop` | the macro, then the instruction |
| a macro that calls itself | SjASMPlus 1.24.0 crashes at 540 calls deep |
| `DEFARRAY arr 1, "x,y", <2,3>`, `DEFARRAY+`, `1,,3`, `1 junk` | items read as arguments; appended; an empty item; one item |
| `arr[i-1]`, `arr[[1]]` | an expression the host evaluates; brackets are a syntax error |

Over the same corpus the runner still refuses none of the 1,357 accepted
sources, and every macro in them now runs; seven repeats are left for 4e.
The same limits apply: a stand-in host, and no comparison of output.

The runner nests macro calls up to 512 deep and reports deeper nesting as
unsupported, since SjASMPlus crashes not far past that. Each line a macro
brings in is added to the provenance before it is substituted, so an
argument traces to the parameter's place in the body, then to the call.
The host hears `enter_macro` and `leave_macro` around each body, and
evaluates `DEFARRAY` indexes through `evaluate_index`. SjASMPlus stops
splitting at colons inside a `LUA` block in a macro body; the runner does
not, as Lua is not supported yet.

## What 4e measured

Repeats follow `DupWhileImplementation`, `shouldRepeat`, `dirEDUP` and
`PrepareLine`, and the dot repeater follows `ParseDirective`. The dot
repeater was not in this plan's design; it is a repeat too, and was found
while reading `ParseDirective`, so 4e covers it. Measured on SjASMPlus
1.24.0:

| Source | SjASMPlus 1.24.0 |
|---|---|
| `DUP 3`, `REPT 2`, `.dup 2`, each with any of `EDUP`, `ENDR`, `ENDW` | the body runs that many times; any end word ends any repeat |
| `DUP 0`; `DUP -1` | nothing; refused, the body runs once as ordinary lines, and its `EDUP` is refused |
| `DUP n` before `n equ 2` | refused as a forward reference, yet `00 00`: the value is still used |
| `DUP 3, i` with `db i`, then `db i` after it | `00 01 02 02`: a `DEFL` index |
| `DUP 2, i` after `i equ 5`; `DUP 2, 3`; `DUP 2 x` | refused once, and each still runs |
| `DUP 2` around `DUP 3` | the inner repeat is read again on each pass |
| `define+ X 2` in a body; `__COUNTER__`; `__LINE__` | substituted afresh each pass; the line written on |
| `WHILE c < X`, with `X` redefined in the body | the condition keeps its first substitution |
| `WHILE 1, 3`; `WHILE 1, 0`; `WHILE 1` with an empty body | 4 passes, 1 pass, 100,001 passes, each then refused as an infinite loop |
| `WHILE 1, )`, `WHILE 1 2` | refused, and the body is read but never runs |
| `WHILE n` before `n equ 0` | a warning, and no pass |
| `lbl DUP 2` | `lbl` is defined |
| `lbl EDUP`, `x: EDUP`, ` edup:`, `EDUP junk`, `edup+1` | all end the body; `lbl` is never defined |
| `EDUP` in column 0; `Edup` | not an end: a label, and no directive |
| `ENDM` ending a `DUP` | ends it, with a warning |
| an `EDUP` with no repeat; a repeat with no end | refused |
| `IF` inside a body; one left open | each pass's `IF` is its own; an open one is refused on each pass |
| `IF 1`, `DUP 3`, `db 1`, `ENDIF`, `EDUP` | refused, and the repeat ends after one `db 1`; a `WHILE` ended so is also refused as an infinite loop |
| `END` in a body; a repeat after `END` in a macro | the repeat stops; it never runs, though the rest of the macro does |
| `DUP` in a macro; a body that runs past the macro's end | `07 07`; the arguments are gone when it runs |
| `MACRO` inside a body | refused on each pass |
| `INCLUDE` in a body; a `DUP` in an included file, `EDUP` after it | the file is read on each pass; the body crosses the file's end |
| `db 1 /*` in a body, ` */` after it | the second pass is inside the comment |
| `.3 nop`, `.(2) db 1`, `.2 .2 db 2`, `.(2)nop`, `.0x3 nop` | 3, 2, 4, 2 and 3 times |
| `.3nop`, `.(2 nop`, `.2`; `.0 nop` | refused, and the line does nothing |
| `.X nop` with `X` defined; `.2 m 5`; `.2 DUP 2` | substituted first; a macro call; a `DUP` that reads its own second line |
| `.2 IF 1`, `nop`, `ENDIF`, `ld a,1`, `ENDIF` | `00 3E 01`: each copy's `IF` takes the next block; the same in a `DUP` or macro |
| `.3 IF 1`, `nop`, `ENDIF`, then the end of the file, a `DUP` pass or a macro | `00`, then "No ENDIF" for each copy after the first |
| `.2 MACRO m`, `nop`, `ENDM` | the first copy defines `m`; the second is refused as a duplicate and reads nothing; in a `DUP`, both are refused |
| `IF 1`, `.2 ENDIF`, `nop`, `ENDIF` | each copy refused as an `ENDIF` with no `IF`; the block ends at the real `ENDIF`; in a `DUP`, each copy ends the repeat |
| `.2 s {`, `1 }`, for a structure `s` | "closing } missing" for each copy: a copy reads no lines to close a brace |
| `.3 m`, where `m` runs `END` | all three copies run, `END` and all |

A repeat's body is read raw into the runner, which then pushes a repeat
frame beside the file and macro frames. Reading is global, not part of a
frame, so a body crosses the end of a file or macro body as it does in
SjASMPlus. The host evaluates counts and conditions through
`evaluate_repeat`, which also says whether a label has no value yet, and
sets an index through `set_index`. The runner stops with an unsupported
report once repeats have run 10,000,000 lines in a pass, as PasmoNext's
expander does; SjASMPlus sets no limit.

The dot repeater's copies wait in the frame it was written in. Each copy
runs as a line of that frame, and a copy that reads on, an `IF`, `MACRO`,
`DUP` or `LUA`, reads the lines after the dot repeater before the next copy
runs, as `ParseDirective` parses each copy where it stands. 4e first ran
the dot repeater as a repeat of one line, which refused every `IF` or
`MACRO` after it; the cases above were measured to fix that.

Over the same corpus, with the same stand-in host, the runner refuses none
of the 1,357 accepted sources, `bytes` and `digest` alike, and reports
nothing as unsupported. Six of them use repeats, all probes. The stand-in
host evaluated eight repeat counts. Seven were numbers it could read, and
in those five sources the runner handed over as many `nop` lines as
SjASMPlus assembled bytes. The eighth, `DUP n+1` with `n equ 2`, it valued
at 0, so the runner repeated nothing where SjASMPlus repeated three
times. That is the stand-in host's guess, not the runner's. No other output
was compared with SjASMPlus's; that is 4f's listing comparison, and byte
proof still waits on Asm198x's byte gate.

## Pull requests

- **4a. Reader**: segments, colons, comments, continuation and runtime
  includes. **Done 2026-11-30** (#78).
- **4b. Substitution**: defines, arrays, the counters, and macro arguments
  as text. **Done 2026-11-30** (#80).
- **4c. Runner and conditionals**: the segment loop, the `IF` family,
  `END`, and problems counted only on segments that run. A statement colon
  inside a segment is reported, as above. **Done 2026-11-30** (#82).
- **4d. Macros**: definition, calls, argument forms (`<...>`, quotes,
  named) and dynamic scope, with `DEFARRAY`, whose items are read as
  arguments. **Done 2026-11-30** (#84).
- **4e. Repeats**: `DUP`, `REPT` and `WHILE`, with the index label and the
  iteration guard, and the dot repeater. **Done 2026-11-30.**
- **4f. Public**: `Profile::SJASMPLUS_1_24_0` and `with_zxnext` become
  public. The fuzz targets run both profiles, and the corpus check this
  plan describes becomes a standing test. A replay of Asm198x's verdict
  sources proves every accepted source parses and runs. It counts every
  accepted outcome, `bytes` and `digest` alike, and fails if the number of
  accepted sources drops, so a filter cannot quietly leave the curriculum
  programs out. It also compares the runner's output with SjASMPlus's
  listing, as below. **Added 2026-11-30. Done 2026-12-01** (#92, #94).

### 4f: comparing the runner's lines with SjASMPlus's listing

Agreed 2026-11-30, after the corpus check of 4c and 4d was found to show
only that nothing was refused. This check shows the runner hands over the
lines SjASMPlus assembles, with the same text, without waiting for
Asm198x.

SjASMPlus 1.24.0 writes a listing with `--lst` and a symbol table with
`--sym`, both from its final pass. Measured, the listing marks a skipped
line with `~`, a line a macro or repeat brings in with `>`, and a line
from an included file with `+` after its line number, and it opens and
closes each file by name. Every line is listed after substitution, with
its comment kept: `DEFINE X 5`, then `db X ; c`, is listed as `db 5 ; c`.
Each pass of a repeat is listed.

- **Fixtures.** For each accepted source, a script records SjASMPlus
  1.24.0's listing and symbol table beside it, made with the pinned
  version, so the test needs no SjASMPlus.
- **Host.** The test's host evaluates conditions and array indexes from
  the recorded symbol values, with a small evaluator for the operators
  conditions use. An expression it cannot evaluate fails the test, rather
  than being guessed as 0, which is what hid the gap in 4c and 4d.
- **Comparison.** The lines the runner hands over, in order, must match
  the listing's lines that ran: those not marked `~`, apart from the
  lines the runner keeps to itself, such as conditionals, `DEFINE`,
  `UNDEFINE`, `DEFARRAY`, `INCLUDE`, macro definitions and `ENDM`. Each
  pair is compared as text, with comments dropped and blanks normalised,
  and by file and line where the listing gives them.
- **What it shows.** That the runner takes the branches SjASMPlus takes in
  its final pass, runs the same includes, macro calls and repeat passes,
  and substitutes every line to the same text. It does not show bytes or
  label values, which remain Asm198x's byte gate; nor branches that differ
  between passes, since the listing is the final pass only.
- **It must be able to fail.** Before it is trusted, a deliberate break,
  such as inverting a condition or dropping a macro line, must turn it
  red.

### 4f: agreed 2026-12-01

Agreed with Steve on 2026-12-01, settling what 4f left open.

**The public surface.** Making only the profile public would leave the
runner unreachable, and the public `Expander`, which is PasmoNext's, would
run SjASMPlus source by PasmoNext's rules without a word. So 4f makes both
public, and Asm198x's step 5 drives the runner:

- `Profile::SJASMPLUS_1_24_0` and `Profile::with_zxnext`.
- `expand::sjasmplus::Runner`, made once per pass from the root file's path
  and text, the include search paths, a loader and a SjASMPlus profile. It
  hands over the same `ActiveLine` the PasmoNext expander does, and gives
  its diagnostics and provenance. It refuses a profile that is not
  SjASMPlus's.
- `expand::sjasmplus::Host`, the runner's own host: conditions, repeat
  counts and indexes, array indexes, `IFUSED`, and macro entry and exit.
  `Evaluated` gets a constructor, so a host outside this crate can build
  one.
- `expand::sjasmplus::Defines`: SjASMPlus's predefined names for a pass,
  to which the caller adds its own, such as `-D` options, `__DATE__` and
  `__TIME__`.
- The PasmoNext `Expander` refuses the SjASMPlus profile with
  `ParseError::Unsupported`, which names the tool and version. `ParseError`
  is `#[non_exhaustive]`, so the new variant breaks nothing. `format` and
  `predefine` refuse it too: on SjASMPlus source the formatter dropped
  `: nop` after a statement and moved code into a block comment, and
  SjASMPlus's `-D` defines text, which `Defines::define` does. Lowering
  stays PasmoNext's until Asm198x's step 5.

**Where the fixtures live.** In this repository, under
`crates/z80-asm/tests/data/sjasmplus/`, and out of the published crate.
Asm198x's verdict sources are read through its `verdict-corpus` crate,
which is never published, and links between repositories go only through
published versions, so a copy is what lets this test stand in this
repository's CI. Each source sits beside SjASMPlus 1.24.0's untouched
listing and symbol table, as the evidence. A script in `scripts/` rebuilds
them from an Asm198x checkout and refuses any SjASMPlus but 1.24.0. It
writes a manifest naming the Asm198x commit the sources came from, the
SjASMPlus version, and the expected count for each suite and outcome; the
test fails if a count drops, so leaving sources out is a change to the
manifest, not a quiet filter.

**The curriculum programs come from code-samples, under its MIT licence.**
Asm198x's curriculum verdicts hold only a key into `code198x/code-samples`:
a path, the dialect and the file's SHA-256. Asm198x copies none of them and
checks out a pinned revision in its CI. A listing holds the program's text,
so committing listings copies the source either way. Agreed with Steve on
2026-12-01: copy the programs, with code-samples' licence beside them and
the pinned revision in the manifest, so the check stands alone here.

**The curriculum programs due for removal stay out.** Gloaming and The
Long Night are 96 of the 161 curriculum programs. They are due for
removal and are not built on, and with them the fixtures would be about
12 MB rather than about 4 MB. The manifest records that they are left out.
The gate counts 1,196 `bytes` and 65 `digest` sources. Measured with
SjASMPlus 1.24.0 on 2026-12-01:

| Suite | Sources | Source text | Listing and symbols |
|---|---|---|---|
| form | 826 | 0.03 MB | 0.11 MB |
| fuzz | 200 | 0.02 MB | 0.07 MB |
| probe | 170 | 0.01 MB | 0.05 MB |
| curriculum, kept | 65 | 1.1 MB | 2.5 MB |
| curriculum, Gloaming and The Long Night | 96 | 3.0 MB | 5.5 MB |

The form and fuzz sources are mostly one instruction, so the probes and the
curriculum programs carry most of the check.

**Two pull requests.**

1. The public surface above, documented, with the fuzz targets running both
   profiles: lexing and parsing with each, and expanding with the PasmoNext
   expander and the SjASMPlus runner. Lowering stays PasmoNext's, as the
   SjASMPlus walk is Asm198x's step 5.
2. The recording script, the fixtures and manifest, and the comparison test
   with its host, shown able to fail.

### 4f: what the listing check found

Recorded on 2026-12-01 from Asm198x `391eda90` and code-samples `d33e74f3`,
Asm198x's pin. Asm198x had added three form cases since the scratch run,
so the gate counts 829 `form` cases, 200 `fuzz`, 170 `probe` and 65
curriculum programs: 1,264 sources, every one reproducing its verdict's
bytes or digest. The runner hands over, for every one, the lines the
listing shows SjASMPlus ran, by text and by line number, with no
diagnostics and no expression its host could not evaluate.

Reading the listings needed four rules, each from what SjASMPlus wrote:

- Warnings are written into the listing, as `0002.asm(1): warning: ...`;
  they are not lines.
- A structure's fields are marked `~`, but are read as fields, and the
  runner hands them over.
- A structure instance whose braces span lines is one line to the runner,
  as SjASMPlus reads it, and one for each line in the listing.
- In its final pass SjASMPlus uses a label's value from the pass before
  until the line that defines it, and the listing says so: `Label has
  different value in pass 3: previous value 0 not equal 2`. The host uses
  that value until then; the symbol table has only the final one.

What it covers. The curriculum programs give 31,609 of the 35,428 lines
compared, but use no macros, repeats or conditionals, so they check
reading, colons, comments and labels. The probes carry the preprocessing:
56 lines brought in by macros, repeats or dot repeaters, 192 lines the
runner keeps to itself, and 88 skipped. Breaking the runner on purpose
turned the check red each time: inverting `IF` in 21 cases, dropping each
macro's first line in 4, substituting no defines in 6, running repeats one
pass short in 7, and dropping macro arguments in 8. The check is real, and
thin where the corpus is thin; a larger probe suite would widen it.

Fuzzing the runner in the first of these found that a macro calling
itself copied every outer call's arguments at each level, so 512 levels
ran out of memory. A call now leaves out the outer arguments its own
hide, which the first match found anyway, so it keeps one scope's worth.

Each is verified by unit tests of measured cases, citing the probe or the
source line, and by PasmoNext's unchanged corpus.
