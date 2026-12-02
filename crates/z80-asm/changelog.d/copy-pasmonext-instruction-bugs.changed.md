- **PasmoNext 0.1.3's instruction bugs are copied, not refused.** Under
  198x's new decision to copy the reference, bugs included, lines PasmoNext
  miscompiles now assemble to PasmoNext's bytes, each with a warning
  saying what PasmoNext does: `sbc hl,1234h` is the Next's `ADD HL,nn`,
  `ld h,ixh` is `LD IXH,IXH`, `rl ixh` has no displacement byte, `ret a`
  is `ret`, and the Next's `push nn` is written low byte first. Each is a
  new `Quirk` variant. The 8080 warning now falls as PasmoNext's does, on
  `out (n),a` and not on `jp (c)`. All 280,371 swept lines now match
  PasmoNext's bytes. Under SjASMPlus these lines are refused as before.
