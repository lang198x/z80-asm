- **`DS 0` in the last byte of memory** now takes the address from `$10000`
  back to 0, as SjASMPlus 1.24.0 does. So does any block whose own bytes fill
  it, such as `DS 1,5`, and an empty block in a structure. `Lowered::wraps`
  says after which statements ([#249](https://github.com/lang198x/z80-asm/pull/249)).
- **`x @EQU 5` and `x @DEFL 5`** are refused, as in SjASMPlus, which reads
  neither word after an `@`.
