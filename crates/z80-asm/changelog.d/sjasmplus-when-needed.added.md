- **SjASMPlus's warnings for quoted literals.** Lowering a SjASMPlus line
  now reports the warnings SjASMPlus 1.24.0 gives for its quoted
  literals, in SjASMPlus's words: each unknown escape (`"\q"`), each empty
  literal (`db 1,""`) and, where it is read as a value, its conversion to
  0, and each value of more than four bytes it truncates
  (`x equ "abcde"`). They come through `Lowered::warnings`, and
  as the new `Warning` type in `Lowered::warned`.
