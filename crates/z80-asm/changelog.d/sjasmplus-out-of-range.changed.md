- **SjASMPlus values too wide for their place are cut down, as SjASMPlus
  cuts them.** A bit number, `rst` address or `im` mode is read as a byte
  first, with SjASMPlus's `value … is truncated to 8bit value` warning in
  the new `Warning::Truncated`, so `bit 256,e` is `bit 0,e`. `test`,
  `nextreg`, `push nn` and `add bc,nn` on the Z80N take any value, not
  only one that starts with a number or a name, as PasmoNext 0.1.3 wants.
  `add`, `adc` and `sbc` start over after each instruction, so
  `add hl,a,b` is `add hl,a : add a,b`; a bare `mirror` is `mirror a`; and
  an indexed shift or `res`/`set` copies only into a register
  ([#116](https://github.com/lang198x/z80-asm/pull/116)).
