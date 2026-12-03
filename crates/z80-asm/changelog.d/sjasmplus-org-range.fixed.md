- **A SjASMPlus `ORG` outside 0 to $FFFF.** It is cut to 16 bits with
  SjASMPlus 1.24.0's truncation warning, as `dirORG` does without
  `--longptr`: `org $10000` is 0 and `org -1` is $FFFF. Asm198x refused it
  ([#138](https://github.com/lang198x/z80-asm/pull/138)).
