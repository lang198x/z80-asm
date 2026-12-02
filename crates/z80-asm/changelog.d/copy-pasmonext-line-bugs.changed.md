- **PasmoNext 0.1.3's line and directive bugs are copied, not refused.**
  Each is measured on PasmoNext and comes with a warning saying what it
  does:
  - text after `ORG`, `STACK`, `RSSET`, `ALIGN`, `SAVEBIN`, `STRUCT`,
    `ENDS`, `HEX` and `ENDM`, and after `ELSE` or `ENDIF` in a skipped
    branch, is dropped;
  - `ret:` is `ret`;
  - `RSSET` reads only a number;
  - `SAVEBIN` skips or saves nothing where its address or size is not a
    number or a name;
  - a structure's `db 1,` is two bytes;
  - `HEX 0ABh` is `0A 0B`;
  - a name's `$` is stripped with the characters before it, so `ab$c` is
    `ac`.

  The parser keeps dropped text as a new `IGNORED` node, and
  `Expander::warnings` reports the expander's warnings. `HEX` with a pair
  that does not start with a hex digit stays refused, because PasmoNext
  writes an uninitialised byte there.
