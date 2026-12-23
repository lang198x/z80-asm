- **SjASMPlus's `SIZEOF` is read.** It asks for the new `Place::LabelSize`.
  `lower::label_size` says what a line's label counts as, and
  `Runner::take_size_marks` gives the `::` and `:.:` marks and where macros,
  files and modules start and end.
