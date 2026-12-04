- **SjASMPlus's `[sldswap]`, `[noramtop]` and `[devramtop]` warnings,**
  from the runner, as SjASMPlus 1.24.0 gives them: a macro or included
  file that ends with `SLDOPT swapon` and `swapoff` unpaired; a RAMTOP
  given to a device that keeps none; and a device reopened with another
  RAMTOP, which only a name written in capitals can do. A pass that runs
  one `DEVICE` line only sets that device before the next pass begins, as
  SjASMPlus does: `Runner::global_device` and `Runner::set_global_device`
  carry it ([#159](https://github.com/lang198x/z80-asm/pull/159)).
