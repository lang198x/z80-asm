- **SjASMPlus's `[fwdref]` warning.** An `IF`, `IFN`, `ELSEIF` or `WHILE`
  condition using a label with no value yet in this pass is warned of,
  quoting the line as SjASMPlus 1.24.0 does for each directive. The
  runner asks its host through `Host::evaluate_condition`, which falls back
  to `evaluate` with no forward reference, and `Warning::is_early` marks it
  as one SjASMPlus gives before its last pass only
  ([#153](https://github.com/lang198x/z80-asm/pull/153)).
