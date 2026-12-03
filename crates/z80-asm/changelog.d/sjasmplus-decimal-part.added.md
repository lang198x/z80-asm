- **A SjASMPlus number's decimal part,** read and thrown away as SjASMPlus
  1.24.0 does: `1.5` is 1, warned of as `decimal part is ignored`. Its
  digits must be in the number's base, and after a suffix letter that sets
  the base, as in `12h.5`, the `.` is not part of the number
  ([#141](https://github.com/lang198x/z80-asm/pull/141)).
