- **SjASMPlus `SAVEDEV` and `SAVE3DOS`.** Both are now read and checked, with
  SjASMPlus 1.24.0's messages. They arrive as `FileCommand::Pages` and
  `FileCommand::Plus3Dos`, for the assembler to write the file. `FileCommand`
  can now be compared and printed for debugging
  ([#207](https://github.com/lang198x/z80-asm/pull/207)).
