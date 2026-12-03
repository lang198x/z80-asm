- **SjASMPlus's `SAVEBIN`, `SAVETAP`, `SAVECPR`, `SAVENEX`, `CSPECTMAP`,
  `LABELSLIST` and `SLDOPT`, as SjASMPlus 1.24.0 reads them.** Each
  becomes the operation Asm198x's engine answers from the device's
  memory once the assembly is finished, with 1.24.0's checks: a device
  for each, the Amstrad Plus for `SAVECPR`, and `SAVEBIN`'s ranges.
  `SAVETAP`'s forms other than `CODE` and `BASIC` with five values, and
  the `SAVENEX` commands other than `OPEN`, `CORE`, `AUTO` and `CLOSE`,
  are not lowered yet ([#135](https://github.com/lang198x/z80-asm/pull/135)).
