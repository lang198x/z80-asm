- **SjASMPlus strings read as SjASMPlus reads them.** Under the SjASMPlus
  profile, a character outside ASCII is its UTF-8 bytes. Single-quoted
  strings take no escapes and write a doubled quote as one. Double-quoted
  strings take SjASMPlus's escapes and keep any other backslash as
  written, so `"\x41"` is four bytes. As a value, a string packs its bytes
  big-endian, keeping the last four, so `'ab'` is `$6162`, and `dw "ab"`
  writes that value. `db ""` is refused. 25 string expressions and 40
  data lines measured on SjASMPlus 1.24.0 hold it to this. On Asm198x's
  SjASMPlus gate it clears 134 named cases.
