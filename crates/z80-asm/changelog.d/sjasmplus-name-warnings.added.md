- **Two more of SjASMPlus's warnings.** A label, `EQU`, `DEFL` or
  structure whose full name is one of SjASMPlus 1.24.0's operator words,
  such as `low` or `XOR`, gives `[opkeyword]`. A `\` in the file name of
  `INCBIN`, `SAVEBIN`, `SAVETAP`, `SAVECPR`, `SAVENEX OPEN` or
  `CSPECTMAP` gives `[backslash]`, and becomes `/` in every file name, as
  SjASMPlus writes and reads them
  ([#145](https://github.com/lang198x/z80-asm/pull/145)).
