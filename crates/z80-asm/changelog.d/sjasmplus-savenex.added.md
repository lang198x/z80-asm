- **The rest of SjASMPlus's `SAVENEX`.** `CFG`, `CFG3`, `BAR`, `BANK`,
  `COPPER`, `PALETTE`, `SCREEN` and `CLOSE` with files are lowered to
  `FileCommand::Nex`, with the files they name read. `OPEN`, `CORE`, `AUTO` and
  a plain `CLOSE` stay the operations they were.
  ([#242](https://github.com/lang198x/z80-asm/pull/242))
