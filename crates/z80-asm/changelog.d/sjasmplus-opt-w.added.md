- **SjASMPlus's `OPT --syntax=w`,** which makes every warning an error,
  where it was refused as not supported yet.
  `ActiveLine::warnings_are_errors` and `Runner::warnings_are_errors` say
  when it is on, for the assembler to refuse a warning with its text, as
  SjASMPlus 1.24.0 does; `OPT reset` turns it off again
  ([#161](https://github.com/lang198x/z80-asm/pull/161)).
