- **SjASMPlus instructions with several pairs of operands assemble.**
  `ld b,4,c,6` is two loads, and `in`, `out`, `nextreg`, `jp`, `jr` and `call`
  take pairs the same way. So do `in f,(c)`, `in (c)` and `in a,5`
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
