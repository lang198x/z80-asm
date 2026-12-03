- **SjASMPlus's names, as SjASMPlus 1.24.0 gives them.** `MODULE`,
  `ENDMODULE` and `ENDMOD` nest modules; a label is qualified under the
  module, the last plain label or the macro call, with `@`, `!` and `@.`
  read as SjASMPlus reads them; and each name a line uses is found by
  SjASMPlus's search, a module's own name before a global one. Temporary
  labels (`1`, `1B`, `1F`) work in jumps, and any word in an expression is
  a name. The SjASMPlus runner gives each line its naming, and the new
  `Known::resolve` lets a host's names follow it; `Label::name` now gives a
  temporary label's digits ([#122](https://github.com/lang198x/z80-asm/pull/122)).
