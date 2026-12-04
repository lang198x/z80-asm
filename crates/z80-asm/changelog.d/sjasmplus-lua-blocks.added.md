- **SjASMPlus's runner hands `LUA` blocks to a host that runs Lua,**
  through a new `Host::runs_lua`: each block is read up to its `ENDLUA`
  in whole lines, as SjASMPlus 1.24.0 reads it, and given as an
  `ActiveLine` whose `lua()` is a `LuaBlock` with its script and passes.
  While the script runs, `Runner::inject` runs a line at once, as `_pc`
  and `_pl` do; `define_text`, `argument_text` and `set_define` read and
  set defines and macro arguments; and `module` gives the module. A new
  `Warning::LuaMachineCode` is SjASMPlus's `luamc` warning, for the host
  to give. A host that does not run Lua sees no change
  ([#168](https://github.com/lang198x/z80-asm/pull/168)).
