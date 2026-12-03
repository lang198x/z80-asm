- **`Known::last_pass`, and SjASMPlus's division by zero.** A value
  SjASMPlus needs as it reads the line makes a division or remainder by
  zero 0, as its `ParseExpMul` does, and refuses it with "Division by
  zero" only when `last_pass` says this is the last pass. The method
  defaults to `true`, so an assembler that does not say lets nothing
  through ([#127](https://github.com/lang198x/z80-asm/pull/127)).
