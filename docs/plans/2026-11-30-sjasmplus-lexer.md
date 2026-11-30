# Plan: SjASMPlus step 2, the profile's lexical axes

**Status:** Done 2026-11-30 (#61, #62). Agreed the same day, with design
points 2 and 4 as written: a spanning block comment is one token per line,
and the profile stays crate-private until step 4.
**Parent:** step 2 of [the SjASMPlus profile plan](2026-10-26-sjasmplus-profile.md).
**Binding records:** Lang198x's
[shared syntax layer decision](https://github.com/lang198x/lang198x/blob/main/decisions/shared-syntax-layer.md)
and 198x's
[assembly source layer decision](https://github.com/stevehill1981/198x/blob/main/decisions/assembly-source-layer-moves-to-lang198x.md).

Teach the lexer SjASMPlus 1.24.0's tokens, as profile data, without changing
a single PasmoNext token. Every rule below was measured by assembling a short
source with SjASMPlus 1.24.0 (`/usr/local/bin/sjasmplus`, the version Asm198x's
arbiter pins) and reading its exit code, output bytes and messages.

## What was measured

### Comments

| Source | SjASMPlus 1.24.0 |
|---|---|
| `db 1 ; c`, `db 1 // c` | comments; `#` is not one |
| `db 1 /* c */, 2` | `01 02`: a block comment is whitespace |
| `db 1/**/2` | refused: the comment separates `1` and `2` |
| `db 1 /* a /* b */ , 2 */ , 3` | `01 03`: **block comments nest**, to any depth |
| `/*/ , 2 */` | one comment: `*/` cannot reuse the opening `*` |
| `db "/*", 1` | `2f 2a 01`: no comment inside a string |
| `db 1 ; /* x` then `db 2` | `01 02`: no comment opens inside a line comment |
| `db 1 /* ; */, 2` | `01 02`: `;` and `//` mean nothing inside a block comment |
| `db 1 /* c` then `db 2` at the end of the file | `01`, exit 0: an unclosed block comment runs to the end of the file, with no error or warning |
| `db 1, /*` then `x */ 2` | line 1 is refused (*Expression expected*) and `2` is refused as an instruction: a comment that spans lines ends the statement it started in, and what follows `*/` is read as a new line |
| `*/ db 2` after a spanning comment, `/* x */ nop` | `db 2` and `nop` assemble: a word after a block comment is not in column 0 |

### Numbers

| Source | SjASMPlus 1.24.0 |
|---|---|
| `$2A`, `#2A`, `0x2A`, `0X2A`, `2Ah`, `0FFh` | hexadecimal |
| `%101`, `0b101`, `0B101`, `101b` | binary |
| `17o`, `17q`, `0q17` | octal; `0o17` is refused |
| `17d` | decimal; `0d17` is refused |
| `FFh` | a name, not a number |
| `&2A`, `&H2A` | refused: `&` is not a number prefix |
| `$G`, `#G` | refused (*Digit not in base*): `$` and `#` followed by a letter or digit always start a number |
| `%G`, `%2`, `db %101`, `-%101`, `( %11 )` | `%` starts a binary number where an operand belongs |
| `5%3`, `5 %10`, `5%%11`, `x %11`, `(5)%3`, `$%3` | 2, 5, 2, 7, 2 and 1: after an operand, `%` is modulo, even when a binary digit follows |
| `$`, `$+1`, `$_` | `$` alone is the current address, and `$_` is `$` then `_` |
| `#`, `#_`, `%` alone | refused: neither is an operator on its own here (`%` between operands is modulo) |
| `0x1'00`, `1'000`, `$1'00`, `%1'0`, `0FF'FFh`, `0x1'0'0` | `'` separates digits |
| `0x1_00`, `1_000`, `%1_0`, `0b1_0`, `$1_0` | so does `_` |
| `1'`, `1_`, `1''0`, `1__0`, `1_'0`, `$FF'` | the number ends before the separator, and the rest is refused: a separator must sit between two digits |
| `0x'10`, `1'h`, `0FF'h` | refused (*Missing next digit*): nor may it follow a prefix or come before a suffix |
| `$FFFFFFFF` | accepted; `$100000000` and `4294967296` overflow: every number, prefixed or not, is limited to 32 bits |
| `12a`, `1e2`, `0x1G`, `1Gh` | refused (*Digit not in base*): a run that starts with a digit is one number |

A run that starts with a digit is read in this order, and the first rule whose
shape matches decides, valid or not:

1. `0x` prefix: hexadecimal (`0x1b` is 0x1B, and `0x1h` is refused).
2. `h` suffix: hexadecimal (`0b0h` is 0xB0, `0bh` is 0x0B).
3. `0b` prefix: binary (`0b1b`, `0b1d` and `0bb` are refused).
4. `0q` prefix: octal (`0q7b` is refused).
5. `b`, `o`, `q`, `d` suffixes (`01b` is 1, `0d` is 0).
6. Otherwise decimal.

### Strings

| Source | SjASMPlus 1.24.0 |
|---|---|
| `"a\"b"`, `"a\\nb"` | double quotes take backslash escapes |
| `'it''s'`, `'a\nb'` | single quotes double the quote, and take no escapes |
| `"a""b"` | refused: double quotes do not double |
| `"x`, `'x` | refused: unclosed |
| `""`, `''` | a warning (*empty string*) |

The lexical rule is the same as PasmoNext's. The escape table differs
(`\e` is 0x1B; an unknown escape such as `\x41` or `\101` is kept as written,
with a warning), which matters for lowering in step 5, not here.

### Names

| Source | SjASMPlus 1.24.0 |
|---|---|
| `a.b`, `a?b`, `a!b`, `a@b`, `a#b`, `_a`, `a_b`, `a1` | names |
| `a$b` | refused: `$` is not a name character, unlike PasmoNext |
| `a%b`, `a&b`, `a~b`, `a^b` | a name, then an operator |
| `a!=b` | the name `a!`, then `=b`: a name takes every name character it can |
| `.a` under a global label, `@a` | local and global names |
| `?a:` | refused as a label; `?a` in an expression is a deprecated operator |
| `!a:` | accepted as a label |
| `ex af,af'`, `ex AF,AF'` | `af'` takes a prime; `bc'` does not |

### Operators and punctuation

| Source | SjASMPlus 1.24.0 |
|---|---|
| `3==3`, `3=3`, `3!=4`, `3<=4`, `3>=4` | comparisons; true is -1 |
| `-16>>>2`, `-16>>2`, `1<<2` | `>>>` is a logical shift right |
| `2<?5`, `2>?5` | 2 and 5: `<?` is minimum, `>?` maximum |
| `6^3` | 5: `^` is exclusive or |
| `7&&1`, `0\|\|1`, `!0`, `~0`, `5&3`, `5\|3`, `5%3` | as in C |
| `3<>4`, `2**3` | refused |
| `5?1:2`, `1 ? 2 : 3` | refused: no conditional operator, and `:` ends the statement |
| `{x}`, `{b x}` with a `DEVICE` | reads device memory: `{` and `}` are tokens |

### Lines in a false `IF`

| Source | SjASMPlus 1.24.0 |
|---|---|
| `dd $100000000`, `dd 12a`, `db "abc`, `` db 1 ` 2 `` inside `IF 0` | no error: lexical problems count only on lines that run, unlike PasmoNext, which tokenises every line as it loads the file |
| `/* x` inside `IF 0`, then `ENDIF`, then `*/` | the comment never opened: `*/` is refused after the `ENDIF` |
| `IF 1`, `/*`, `ENDIF`, `*/`, `ENDIF` | the `ENDIF` inside the comment closed the `IF`, so the last `ENDIF` is refused |
| `IF 1`, `/*`, `ELSE`, `*/`, `ENDIF`, `db 3` | the `ELSE` inside the comment switched branch; the skipped branch did not see `*/`, so the comment stayed open and swallowed `db 3` |
| `/*`, `IF 0`, `*/`, `db 1`, `ENDIF` | the `IF` inside the comment was ignored: `db 1` assembles and `ENDIF` is refused |

Inside an `IF` block, SjASMPlus checks whether a line starts with `ENDIF`,
`ELSE` or `ELSEIF` before it applies block comments, and a skipped branch does
not track them. That is how SjASMPlus reads lines as it runs them, so it
belongs to the expander in step 4, which knows which branches run. The tree
from this step shows comments as the text reads with no conditionals, which
is what an editor or a formatter needs.

## Corrections to the parent plan

The parent plan's table says block comments do not nest. They do. It also
says a block comment that spans lines is trivia on the line it starts on; in
SjASMPlus the text after `*/` is a new line. And it misses `_` as a digit
separator, the 32-bit limit on every number, and `$` not being a name
character. This step's pull request corrects that table.

## Design

1. **The rules that were shared move into the profile.** Name characters, the
   operator table, which prefixes always start a number, the digit-led order
   and the digit separators are hard-coded today because PasmoNext was the
   only dialect. They become fields of `Lexical`, and PasmoNext's values
   reproduce today's behaviour exactly. Proposed fields:
   - `name_start` and `name_continue`: the characters beyond letters (and
     digits, for continuing). PasmoNext: `_ . @`, and `?` followed by a name
     character; `_ . ? @ $`. SjASMPlus: `_ . @`; `_ . ? ! @ #`.
   - `operators`: the symbols, longest first, with their kinds. PasmoNext's
     list is today's `PAIRS` and `single`. SjASMPlus adds `==`, `>>>`, `<?`,
     `>?`, `^`, `{` and `}`.
   - `digit_led`: the ordered rules above, as `Prefix(text, radix)` and
     `Suffix(letter, radix)`. PasmoNext: `0x`, then its suffixes.
   - `digit_separators`, a list, with `separators_between_digits` for the rule
     that a separator needs a digit after it. PasmoNext keeps `$`, unchanged.
   - `alnum_prefixes`: SjASMPlus's `$` and `#`, which start a number when a
     letter or digit follows, the number then running over every letter,
     digit and joined separator. PasmoNext has none; its `&H`, `&O` and `&X`
     keep their meaning as `committed_prefixes`.
   - SjASMPlus's `%` is not a number prefix in the lexer. Whether `%101` is a
     binary number or modulo then 101 depends on whether an operand comes
     before it, which only the parser knows. The lexer always emits `%`, and
     step 3's parser joins it to the number or name directly after it where
     an operand belongs, checking it as binary there.
   - `number_max` replaces `prefixed_max`, with `limit_digit_led` saying
     whether digit-led numbers are limited too. PasmoNext: `$FFFF`, prefixed
     only. SjASMPlus: `$FFFFFFFF`, all.
   - `block_comment`: the opening and closing markers, and whether they nest.
     PasmoNext has none.
2. **A block comment that spans lines is one `COMMENT` token per line.** The
   lexer keeps the nesting depth across lines and emits `NEWLINE` between the
   pieces, so the tree keeps one `LINE` per source line, the statement before
   the comment ends with its line, and the text after `*/` starts a line whose
   first word is not in column 0. That is what SjASMPlus does, with no special
   case in the parser.
3. **New token kinds go at the end of the kind table,** after
   `GETBANK_EXPR`, so no existing kind's number changes: `EQ_EQ`, `SHR_SHR_SHR`
   (`>>>`), `LT_QUESTION` (`<?`), `GT_QUESTION` (`>?`), `CARET`, `L_BRACE` and
   `R_BRACE`.
4. **The profile stays crate-private until step 4.** `Profile::SJASMPLUS_1_24_0`
   holds the lexical rules and a grammar that steps 3 and 4 fill in. A public
   constant before then would ship a profile that cannot parse a SjASMPlus
   program, so it becomes public once step 4's expander runs it.
5. **What this step leaves to step 3:** `:` between statements, column-0
   labels, temporary labels such as `1B` (lexed as numbers here), `!a` as a
   label, `%` as a binary prefix, mnemonic and label case, operator
   precedence, and `{b x}`. The escape table waits for lowering.
6. **What it leaves to step 4:** counting lexical problems only on lines that
   run, and the reader's handling of `ENDIF`, `ELSE` and `ELSEIF` inside block
   comments, as measured above. The lexer reports what it finds; the
   expander decides what counts.

## Pull requests

Each passes format, Clippy, tests and the 95% coverage floor.

### 2a. Shared rules become profile data (no behaviour change)

**Done 2026-11-30** (#61). Over 4,056 files, PasmoNext's tokens, trees and
diagnostics were identical before and after.

Move the hard-coded rules into `Lexical` with PasmoNext's values.

- **Verified by:** the existing lexer, parser and expander tests, unchanged;
  and a before-and-after comparison of PasmoNext token streams over every
  `.asm` file in the fuzz seeds and the 198x curriculum's Spectrum sources,
  recorded in the pull request. Any difference stops the PR.

### 2b. The SjASMPlus profile's lexical rules

**Done 2026-11-30** (#62).

Add the crate-private profile, the new kinds and block comments.

- **Verified by:** one unit test per row of the tables above, each naming the
  measured case and SjASMPlus's result; a property test that any text lexes
  losslessly under the new profile; and PasmoNext's tests and token streams
  unchanged. The fuzz targets reach only public API, so they take the
  profile once step 4 makes it public.
