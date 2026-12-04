- **Names in what the SjASMPlus runner evaluates,** an `IF` condition, a
  `DUP` count, a `WHILE` condition and the like, are read as a line's are:
  under the module, the last label and the macro call, as SjASMPlus 1.24.0
  reads them. `Host::names` tells the host before each, and
  `lower::expression_in` reads an expression under them. A temporary
  label reference with its underscore, `1_b` or `2_f`, is now a value in
  any expression, not only a jump's
  ([#165](https://github.com/lang198x/z80-asm/pull/165)).
