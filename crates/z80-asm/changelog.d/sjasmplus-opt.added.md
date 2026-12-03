- **SjASMPlus's `OPT`, as SjASMPlus 1.24.0 reads it.** The runner keeps
  the options from line to line, with `push`, `pop` and `reset`. Lowering
  honours `--syntax=a` (`,,` separates repeated instructions), `b` and `B`
  (what brackets mean), `f` and `F` or `--nofakes` (fake instructions
  warned of or refused, with the new `Warning::Fake`), `M` (`m` is
  `(hl)`) and `--reversepop`. `w`, `i`, `s`, `--dirbol`, `--zxnext` and
  `-W` are refused as not supported yet; `w` waits until every warning
  SjASMPlus gives is given here
  ([#129](https://github.com/lang198x/z80-asm/pull/129)).
