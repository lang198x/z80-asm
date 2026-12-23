- **Local names in SjASMPlus assignments.** In `next equ .loop`, `.loop`
  belongs to the label before `next`, as it does in SjASMPlus. It was looked
  up under `next` and refused. `=`, `DEFL` and the address in `name STRUCT =
  .loop` are fixed too ([#203](https://github.com/lang198x/z80-asm/pull/203)).
- **Silenced warnings in SjASMPlus structures.** An `-ok` comment on a member's
  line now silences its warning
  ([#203](https://github.com/lang198x/z80-asm/pull/203)).
