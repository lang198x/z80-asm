- **SjASMPlus's `ORG`, `EQU`, `DEFL`, `=` and `ALIGN`, as SjASMPlus 1.24.0
  reads them,** each with a leading dot too, rather than through PasmoNext's
  rules. `ORG`'s label is defined at the address before it, `ALIGN` takes a
  power of two, 4 if none is given, and skips the bytes without a fill
  byte, and `.EQU` now lowers ([#121](https://github.com/lang198x/z80-asm/pull/121)).
