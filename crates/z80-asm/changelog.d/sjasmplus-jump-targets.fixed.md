- **A SjASMPlus jump may go to a label named like a register,** as in `call b`,
  `jr nz,hl` and `djnz (c)`. `jp hl`, `jp ix` and `jp iy` mean `jp (hl)` and so
  on. All were refused before ([#201](https://github.com/lang198x/z80-asm/pull/201)).
