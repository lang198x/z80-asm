- **SjASMPlus's instructions, fakes and repeats.** Under the SjASMPlus
  profile, an instruction repeats for each further operand, as SjASMPlus
  does: `sub b,c` is `sub b : sub c`, and `call z,1,2` is
  `call z,1 : call 2`. Fake instructions expand into the real ones
  SjASMPlus writes, such as `ld bc,de`, `ld hl,(ix+5)`, `ldi a,(hl)`,
  `add de,bc`, `sub hl,de` and `rl bc`. A lone operand to `add`, `adc` or
  `sbc` means `a,operand`. `sli` is `sll`, `ex af` is `ex af,af'`, and
  `xh` and `hx` are `ixh`. The undocumented `set 1,(ix+1),b` and
  `rl (ix+1),c` forms are supported. `(1+2)*3` is a value, `(ix-3+1)` is
  -2, and square brackets around a port are refused. 4,608 lines
  measured on SjASMPlus 1.24.0 hold it to this. On Asm198x's SjASMPlus
  gate it clears 21 named cases.
