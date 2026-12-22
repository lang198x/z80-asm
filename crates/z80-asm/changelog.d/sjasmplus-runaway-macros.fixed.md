- **A SjASMPlus macro that calls itself more than once no longer hangs the
  runner.** Past 512 nested calls it reported an error and carried on, so
  the calls doubled at every level. The run now stops there, as it does
  after 1 GiB of text. SjASMPlus 1.24.0 crashes not far past that depth
  ([#175](https://github.com/lang198x/z80-asm/pull/175)).
