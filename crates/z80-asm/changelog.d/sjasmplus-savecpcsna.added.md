- **SjASMPlus `SAVECPCSNA`.** It is now read and checked, with SjASMPlus
  1.24.0's messages, and arrives as `FileCommand::CpcSnapshot` for the
  assembler to write the Amstrad CPC snapshot. A comma with no start address
  after it is an error, where SjASMPlus writes no file and says nothing
  ([#211](https://github.com/lang198x/z80-asm/pull/211)).
