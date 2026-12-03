- **SjASMPlus's data directives and `ASSERT`, as SjASMPlus 1.24.0 reads
  them.** `DB` and its spellings, `DW`, `DD`, `D24`, `DC`, `DZ`, the
  `ABYTE`s, `DH`, `DG` and `BLOCK`, each with a leading dot too, now lower
  through SjASMPlus's own table, `lower::sjasmplus::directive`, rather
  than PasmoNext's. Values go to the assembler whole, so it can give
  SjASMPlus's `value … is truncated` warning once it knows them; that now
  holds for SjASMPlus's byte operands too. `BLOCK`'s dropped bytes give the
  new `Warning::ShortBlock` ([#119](https://github.com/lang198x/z80-asm/pull/119)).
