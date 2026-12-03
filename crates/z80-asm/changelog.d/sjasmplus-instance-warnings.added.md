- **SjASMPlus's warnings for structure instances.** An instance that
  takes a default too wide for its member warns of the cut, at every
  instance that takes it; a labelled instance at an address the
  structure's `ALIGN` does not divide warns that it is misaligned; and an
  instance at a designed address with no label warns that it does
  nothing, each as SjASMPlus 1.24.0 words it
  ([#147](https://github.com/lang198x/z80-asm/pull/147)).
