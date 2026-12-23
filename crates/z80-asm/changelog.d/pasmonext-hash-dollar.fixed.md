- **PasmoNext's `#$12` is read as the number 12h.** PasmoNext 0.1.3 lets `$`
  separate a `#` from its digits, so source written with `#$` after an
  instruction, such as `jp c,#$1234` or `nextreg #$12,a`, assembles there.
  It was refused here with "'#' is not allowed here"
  ([#177](https://github.com/lang198x/z80-asm/pull/177)).
- **Operands after the Next's `add hl,a` are ignored, with a warning,** as
  PasmoNext 0.1.3 ignores them: `add hl,a,b` is `add hl,a`. The same goes for
  `add ix,a`, `add iy,a`, `adc hl,a` and `sbc hl,a`, which PasmoNext already
  assembled as `add hl,a`
  ([#177](https://github.com/lang198x/z80-asm/pull/177)).
