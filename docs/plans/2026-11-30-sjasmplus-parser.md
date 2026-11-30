# Plan: SjASMPlus step 3, the parser

**Status:** Done 2026-11-30 (#67, #69, #70, #71). Agreed the same day, with
choices A and B as proposed: statements
are siblings in their `LINE`, and step 3 knows every directive's name but
leaves each one's exact meaning to the step that implements it.
**Parent:** step 3 of [the SjASMPlus profile plan](2026-10-26-sjasmplus-profile.md).
**Follows:** [step 2, the lexer](2026-11-30-sjasmplus-lexer.md).
**Binding records:** Lang198x's
[shared syntax layer decision](https://github.com/lang198x/lang198x/blob/main/decisions/shared-syntax-layer.md)
and 198x's
[assembly source layer decision](https://github.com/stevehill1981/198x/blob/main/decisions/assembly-source-layer-moves-to-lang198x.md).

Teach the parser SjASMPlus 1.24.0's line structure, labels, expressions and
vocabulary, without changing a PasmoNext tree. As in step 2, every rule was
measured by assembling short sources with SjASMPlus 1.24.0 and reading its
exit code, bytes and messages. This time SjASMPlus's own source, at tag
`v1.24.0` (commit `8d4679c`), was read first to find the rules: `ReadBufLine`
in `sjio.cpp` reads lines, `ParseLabel` and `ParseLine` in `parser.cpp` read
labels and statements, and `directives.cpp` and `z80.cpp` hold the keyword
tables. Where the source suggested a rule, a measurement confirmed it.

## What was measured

### How SjASMPlus reads a line

`ReadBufLine` cuts the text into lines before anything parses it. Measured:

| Source | SjASMPlus 1.24.0 |
|---|---|
| `nop : ret`, `nop:ret`, `ld a,1:ld b,2 : ld c,3` | several statements, split at each `:` |
| `nop : : ret`, ` : nop`, `nop :` | empty statements are fine |
| `db ":", 1`, `db 1 /* : nop */` | no split inside a string or a block comment |
| `nop ; c : ret` | no split inside a line comment |
| `DEFINE X 1:2` then `db X` | `2` is refused as an instruction: the split happens before any directive reads its operands |
| `5?1:2` | refused at `:2`: there is no conditional operator to protect the colon |
| `db 1,\` then `2` | `01 02`: a `\` right before the line ending joins the lines |
| `db 1 \ 2` | refused: only right before the line ending |
| `db 1` `\r` `db 2`, and `\n\r` | `01 02`: a lone `\r` ends a line, and `\n\r` is one line ending |
| `db x'y` | refused at `'y`: a quote opens a string only after a character that is not a letter or digit |

The last three are lexical, and step 2 missed them.

### Labels

| Source | SjASMPlus 1.24.0 |
|---|---|
| `lbl: nop : ret`, `lbl nop : ret` | a label is the word in column 0; the colon is optional |
| `nop` and `ld a,1` in column 0 | the labels `nop` and `ld`; `a,1` is then refused |
| ` lbl: nop`, ` halt: nop` | an indented word is never a label: `lbl` is refused as an instruction, `halt` assembles, and each `:` splits |
| `   >lbl: nop` | a `>` after the indentation marks a label |
| `1 nop`, `1: nop`, `123 nop` | numeric labels are temporary |
| `jr 1B`, `jr 1F`, `jr 123B` | refer to the nearest temporary label back or forward |
| `dw 1B`, `ld a,1b` | binary 1: only a jump takes a temporary label |
| `jr 1B+1` | refused: the reference must be the whole operand |
| `.loop:` then `djnz .loop`, `dw main.loop` | `.name` is local to the last ordinary label |
| `@g:` | a global label, which also starts a new local scope |
| `!a:` then `dw a` | `!` before a label is accepted; the label is `a` |
| `lbl+1: ld b,5` | an offset label: `lbl` is the address plus 1 (`+*` targets the instruction's operand) |
| `x equ 5`, `x = 5`, `x: equ 5` | constants in column 0; `=` and `defl` may be redefined |
| ` x equ 5` | refused: indented, `x` is an instruction |
| `x equ 5 : nop` | assembles `nop`: the split comes first |
| `Abc:` then `dw abc` | labels are case-sensitive |

### Case

| Source | SjASMPlus 1.24.0 |
|---|---|
| `LD A,1`, `ld A,b`, `DB 1`, `jp NZ,0`, `NOT 0`, `1 AND 3` | keywords, registers, conditions and word operators are all lower or all upper case |
| `Ld a,1`, `Db 1`, `ld Hl,1`, `jp Nz,0`, `Not 0`, `ld a,Ixh` | mixed case is not a keyword: it is read as a name |
| `.db 1` | every directive may also be written with a leading dot |

### Statements, macros and instructions

| Source | SjASMPlus 1.24.0 |
|---|---|
| `MACRO nop` … `ENDM`, then `nop` | the macro runs: a macro is tried before an instruction |
| `@nop` | `00`: `@` before a word skips macros |
| `m MACRO` … `ENDM`, then `m` | a macro may be named by its label |
| `swap a`, `ldh`, `stop`, `nextreg 1,2`, `test 5`, `mul d,e`, `break`, `exit` | refused in the default mode: Game Boy, Z80N and CSpect mnemonics are not instructions unless their CPU is chosen, and a macro may use their names |
| `mulub a,b`, `exa`, `exd`, `sli b`, `inf`, `ld bc,de` | instructions in the default mode |
| `ld a,xh`, `ld a,hx`, `ld a,IXH`, `ld a,high hl` | register spellings: `ixh`, `xh` and `hx` are one register, and `high`/`low` pick a pair's halves |

### Expressions

Measured pair by pair with `dd`, from the loosest level to the tightest:

1. `||`
2. `&&`
3. `|`, `or`
4. `^`, `xor`
5. `&`, `and`
6. `=`, `==`, `!=`
7. `<`, `<=`, `>`, `>=`
8. `<?`, `>?`
9. `<<`, `>>`, `>>>`, `shl`, `shr`
10. `+`, `-`
11. `*`, `/`, `%`, `mod`
12. prefixes: `-`, `+`, `!`, `~`, `not`, `low`, `high`, `abs`, `norel`

Each binary level groups from the left. A prefix may follow any operator
(`2*-3` is -6, unlike PasmoNext). `exist name` asks whether a name is
defined. `defined`, `isdef`, `hi` and `lo` are ordinary names. There is no
`? :`, `<>` or `**`. `%` is binary where an operand belongs and modulo after
one (step 2). `{x}` and `{b x}` read device memory.

## Design

1. **Several statements on a line are siblings in its `LINE`,** separated by
   their `COLON` tokens: `LINE (LABEL) INSTRUCTION COLON INSTRUCTION`. No
   wrapper node, so every PasmoNext tree stays as it is. `Line::statement()`
   keeps returning the first, and a new `Line::statements()` returns them
   all.
2. **Line structure becomes profile data,** each set so PasmoNext reads as
   today:
   - `labels_in_column_0`: a label is the word in column 0 (or after `>`),
     and never anywhere else. PasmoNext decides by the word instead.
   - `statement_separator`: `:` splits statements.
   - `temporary_labels`: a number in label position is a temporary label, and
     `1B`/`1F` as a jump's whole operand is a `TEMP_LABEL_REF` node. The
     lexer's complaint about `1F` as a number is dropped there, the way
     complaints inside raw text already are.
   - `keyword_case`: `AnyCase` for PasmoNext, `LowerOrUpper` for SjASMPlus,
     where a mixed-case word is a name.
   - `macros_before_instructions`, with `@` to skip them.
   - `label_prefixes`: `!` and `@` before a label; offset labels `+n` and
     `+*`.
   - `dotted_directives`: every directive also with a leading dot.
3. **Expressions take two new nodes:** `MEM_READ` for `{x}` and `{b x}`, and
   `TEMP_LABEL_REF`. A binary `%101` is a `LITERAL` holding both tokens.
   Prefix words that take a name, `exist`, reuse `DEFINED_EXPR`.
4. **The instruction set follows the target.** `Profile::SJASMPLUS_1_24_0` is
   plain Z80, as Asm198x's `sjasmplus` dialect is, and `with_zxnext()` adds
   the Z80N mnemonics, as `--zxnext` does. The Game Boy and i8080 modes are
   other targets, left until someone needs them.
5. **Directives:** step 3 knows all 115 names and their dotted forms. It
   reads file names, and the directives with their own syntax, as kept tokens
   (`TEXT`), and everything else as expressions. Each directive's exact
   meaning is measured when steps 4 and 5 implement it.
6. **The lexer gains the three reader rules** above as profile settings:
   `\` before a line ending is trivia, a lone `\r` and `\n\r` end lines, and
   a quote after a letter or digit is not a string. PasmoNext keeps its
   rules.

## Choices

**A. How the tree holds several statements.** Proposed above: siblings in the
`LINE`. The alternative is a `STATEMENT` node around each, which reads more
cleanly but changes every PasmoNext tree that consumers such as Asm198x's walk
and the formatter already read.

**B. How deep step 3 goes on directive operands.** SjASMPlus has 115
directives, most taking expressions, but some have their own syntax:
`DISPLAY "x=",/D,5`, `MMU 0 3, 5`, `OPT push reset --zxnext`, `SAVENEX OPEN`,
`INCLUDE <file>`. Either:
- step 3 gives every directive its exact operand grammar now; or
- step 3 knows every directive's name, reads file names and the directives
  with their own syntax as kept tokens, and reads the rest as expressions.
  Each directive's exact meaning is measured when steps 4 and 5 implement
  it.

The second is proposed: the tree stays lossless and every valid program
parses, without measuring 115 directives before any of them is used.

## Pull requests

Each passes format, Clippy, tests and the 95% coverage floor, and leaves
PasmoNext's tokens, trees and diagnostics identical over the 4,056-file corpus
used in step 2.

- **3a. The reader's lexical rules.** Line continuation, `\r` line endings,
  quotes after letters. **Done 2026-11-30** (#67).
- **3b. Vocabulary.** Mnemonics by target, registers, conditions, keyword
  case, dotted directives, and the directives as choice B decides. It comes
  before line structure so that line-structure tests can tell instructions
  from macro calls. **Done 2026-11-30** (#69).
- **3c. Line structure.** Statements split at `:`, column-0 labels and `>`,
  temporary, local, global, `!` and offset labels, `equ`/`=`/`defl`, `@` and
  macros before instructions. **Done 2026-11-30** (#70).
- **3d. Expressions.** SjASMPlus's levels and prefix words, `exist`, `%` as
  binary, `{ }`, temporary label references, `[ ]` operands. Reading
  SjASMPlus's `ParseExpPrim` added three more: a temporary label with an
  underscore, such as `1_B`, works in any expression, while `1B` works only
  as the first thing in a `call`, `djnz`, `jp` or `jr` operand; `$$`, `$$$`
  and `$$$$` ask for pages and physical addresses; and `?name` reads a
  label that shares a word operator's name. The new nodes, `MEM_READ`,
  `TEMP_LABEL_REF` and `PAGE_EXPR`, have no typed `Expr` view yet, because
  `Expr` is exhaustive and a new variant would break its users; lowering in
  step 5 decides how to view them. **Done 2026-11-30** (#71).

Each is verified by one unit test per measured case, a property test that any
text parses into a tree of itself under the new profile, and the PasmoNext
corpus comparison.
