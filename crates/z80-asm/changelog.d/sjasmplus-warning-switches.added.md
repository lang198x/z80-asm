- **SjASMPlus's warning switches.** `OPT -Wno-out0` turns a named warning
  off, `-Wout0` turns it back on, and `-Wall` and `-Wno-all` set them all,
  including the two that start off: `rdlow`, for `ld a,(5)`, and `decimalz`,
  for `1.0`. SjASMPlus keeps them from pass to pass, so an assembler reads
  `Runner::warning_switches` after each pass and gives it to the next
  ([#246](https://github.com/lang198x/z80-asm/pull/246)).
