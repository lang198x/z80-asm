- **`Runner::take_warnings`** gives the warnings SjASMPlus 1.24.0 gives
  for what its runner reads, each with where it was given: `OPT pop` with
  nothing pushed, `OPT reset push`, `UNDEFINE` of a name no `DEFINE` made,
  `ENDM` ending a `DUP`, `REPT` or `WHILE` body, and a module left open
  when the source ends. `Warning` is now also at `expand::Warning`, and
  builds without the `ir` feature
  ([#149](https://github.com/lang198x/z80-asm/pull/149)).
