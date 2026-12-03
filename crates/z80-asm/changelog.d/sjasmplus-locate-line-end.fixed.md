- **A problem at the end of a SjASMPlus line now has a place.** An empty
  span where a value was expected, as after `ld a,`, covers no byte a file
  holds, so `Runner::locate` found nothing and the assembler reported it
  nowhere. It is now placed just after the line's last character
  ([#130](https://github.com/lang198x/z80-asm/pull/130)).
