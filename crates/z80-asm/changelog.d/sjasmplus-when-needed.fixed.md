- **`&&` and `||` under SjASMPlus read both sides,** as SjASMPlus does, so
  `0&&(1/0)` is refused for its division and `0&&undefined` for its name.
- **A SjASMPlus line ends at its first NUL byte.** `db 'A<NUL>B'` is an
  unterminated string and ` nop<NUL> garbage` is `nop`; a colon after the
  NUL still starts a new segment.
- **`ldi` and `ldd` under SjASMPlus read a register they have no fake for
  alone,** as the plain instruction, and go on after a comma:
  `ldd bc,de` is `ldd : ldd`. These lines were refused before.
- **A SjASMPlus value needed as the line is read,** such as a `DS` count,
  is refused with "Label not found: name" when a name has no value, not
  with PasmoNext's advice to define it above.
