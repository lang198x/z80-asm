- **SjASMPlus's `DEVICE`, `SLOT`, `PAGE` and `INCBIN`, as SjASMPlus 1.24.0
  reads them.** The device table follows 1.24.0's `devices.cpp`, and the
  runner keeps the device from line to line. `SLOT` takes a slot's exact
  start address too; `SLOT` and `PAGE` without a device only warn; and
  `DEVICE ZXSPECTRUMNEXT` turns on the Next's instructions for the rest
  of the pass. `INCBIN` takes an offset and a length from either end of
  the file. `DEFDEVICE`, `MMU` and `ORG`'s page are not lowered yet
  ([#133](https://github.com/lang198x/z80-asm/pull/133)).
