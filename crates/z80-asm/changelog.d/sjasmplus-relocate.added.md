- **SjASMPlus's relocation.** `RELOCATE_START`, `RELOCATE_END` and
  `RELOCATE_TABLE` are read, and `NOREL` keeps a value from moving with the
  block. `Lowered::relocation`, `Lowered::fixed`, `Lowered::displaces` and
  `Lowered::moving` give an assembler what it needs to build the table
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).
- **A live `__WARNINGS__`.** `Runner::set_warning_count` lets an assembler
  keep SjASMPlus's count up to date as it gives warnings
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).
