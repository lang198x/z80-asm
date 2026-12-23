- **`ENDLUA` in a macro is placed where it is written.** `LuaBlock::end` gave
  the macro's call, so the `luamc` warning named the wrong line. A line break
  in a line a script gives is now a blank, as SjASMPlus 1.24.0 reads it
  ([#181](https://github.com/lang198x/z80-asm/pull/181)).
