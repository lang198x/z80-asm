- **SjASMPlus's `DISP` blocks are lowered.** `DISP`, `PHASE` and `TEXTAREA`,
  with or without a page, and the words that end them, become `PseudoPc`
  operations, and `Lowered::displaced_page` carries the page.
- **The `$$` forms are lowered.** `$$`, `$$$` and `$$$$`, alone or before a
  label, ask the host for a page or a physical address through `Known::place`.
