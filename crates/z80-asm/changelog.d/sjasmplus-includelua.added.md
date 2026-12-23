- **`INCLUDELUA`, and the rest of what a Lua host needs.** The SjASMPlus
  runner hands an `INCLUDELUA` file to a host that runs Lua, as it does a
  `LUA` block, with the file's path in `LuaBlock::path`. A host can now
  evaluate an expression (`Runner::calculate`), read a label
  (`Runner::label_value`) and name one it defines (`Runner::name_label`), all
  under the names in force where the script is
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).
- **A limit on what one `BLOCK` or `DS` makes.** A host that says so in
  `Known::most_bytes` has an over-long one refused before its bytes are made
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).
