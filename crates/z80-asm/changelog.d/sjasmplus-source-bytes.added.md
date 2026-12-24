- **SjASMPlus source that is not UTF-8.** `expand::sjasmplus::source` reads a
  file in Latin-1 or a code page as SjASMPlus does: each byte in a string stays
  the byte that was in the file. A file in UTF-16 or UTF-32 is refused with
  SjASMPlus's message ([#205](https://github.com/lang198x/z80-asm/pull/205)).
