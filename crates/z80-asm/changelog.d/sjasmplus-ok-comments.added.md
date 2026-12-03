- **`-ok` in a SjASMPlus line's comment** silences the named warning
  before it, as SjASMPlus 1.24.0 does: `out (c),0 ; out0-ok` gives no
  warning. It is read from the comment that ends the line, from its `;` or
  `//`, so on a line split at colons only the last statement has it, and a
  macro's lines keep their own. `Warning::id` gives each warning's
  SjASMPlus name, where it has one
  ([#143](https://github.com/lang198x/z80-asm/pull/143)).
