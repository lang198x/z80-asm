- **SjASMPlus values may start with a parenthesis under `OPT --syntax=b`.**
  `ld b,(COUNT-1)*2` is a value, as only parentheses around a whole operand
  mean memory. It was refused, which stopped SpecNext Invaders assembling.
  `jp (5)+1`, `in a,(5)+1`, `add hl,(5)` and `nextreg (5),a` assemble too
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
- **Structures keep their kind in SjASMPlus symbol maps.** A structure's name
  and members are marked as a structure's, and the members of an instance are
  labels at their addresses. All were written as constants
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
- **`.2` in the first column is refused.** SjASMPlus reads it as a label with
  a bad name, not as a repeat
  ([#187](https://github.com/lang198x/z80-asm/pull/187)).
