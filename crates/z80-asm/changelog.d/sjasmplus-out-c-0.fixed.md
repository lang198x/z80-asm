- **SjASMPlus's `out (c),0`.** It assembles as the undocumented `ED 71`,
  with SjASMPlus 1.24.0's warning that a CMOS Z80 runs it as
  `out (c),255`, where it was refused. Any byte that comes to 0 counts, and
  any other value is still an illegal instruction
  ([#137](https://github.com/lang198x/z80-asm/pull/137)).
