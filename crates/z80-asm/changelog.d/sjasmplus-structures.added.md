- **SjASMPlus's structures, as SjASMPlus 1.24.0 builds them.** The runner
  reads `STRUCT` to `ENDS` itself, with each member's default evaluated
  as the line is read, and lowering defines the structure's size and
  member offsets and writes each instance: defaults or initialisers
  (nested, across lines or without braces), member labels, and `= address`
  instances that label without writing
  ([#125](https://github.com/lang198x/z80-asm/pull/125)).
