- **Warnings for an assembler to give, worded as SjASMPlus 1.24.0 words
  them:** `Warning::FileOrg`, an `ORG` that moves the address once bytes
  have gone to the output, and `Warning::LabelChanged`, a label whose value
  in the last pass differs from the pass before. `ActiveLine::silences`
  says whether `-ok` in the line's comment silences a warning, so an
  assembler can follow SjASMPlus for warnings of its own
  ([#154](https://github.com/lang198x/z80-asm/pull/154)).
