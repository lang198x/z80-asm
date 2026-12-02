# SjASMPlus 1.24.0 listings

Every source Asm198x's verdicts record SjASMPlus 1.24.0 accepting, beside
the listing (`.lst`) and symbol table (`.sym`) SjASMPlus wrote for it.
`tests/sjasmplus_listings.rs` checks that the SjASMPlus runner hands over
the lines each listing shows SjASMPlus ran.

- `form/`, `fuzz/` and `probe/` are Asm198x's own sources, from its
  `crates/asm198x/tests/verdicts/`.
- `curriculum/` holds programs from
  [code198x/code-samples](https://github.com/code198x/code-samples), under
  its MIT licence, in `curriculum/LICENSE`. Gloaming, The Long Night and
  Shadowkeep are left out, as those courses are defunct.
- `cases.tsv` names each case; `manifest.json` gives the Asm198x and
  code-samples commits, the SjASMPlus version, and the counts.

Record them again with `scripts/record-sjasmplus-listings.py`, which
checks each case reproduces its verdict. Leaving sources out also means
changing the counts in the test.
