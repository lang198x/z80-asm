- **SjASMPlus's `ABS`, `U16`, `NOREL`, `PAIR(hi,lo)`, `EXIST` and
  `?name`,** each as SjASMPlus 1.24.0 reads it: `EXIST` may put its name
  in parentheses, `PAIR` warns of a value too wide for a byte, and `?name`
  warns that it is deprecated. An operator word now counts only where a
  blank, a comment, the line's end or, after a prefix word, `(` follows
  it, so `low-5` is the label `low` minus 5
  ([#140](https://github.com/lang198x/z80-asm/pull/140)).
