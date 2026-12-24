- **The R800's multiplies in SjASMPlus source.** `mulub a,b` and
  `muluw hl,bc`, which the MSX turbo R's processor has, are now lowered. They
  were recognised but always refused
  ([#246](https://github.com/lang198x/z80-asm/pull/246)).
