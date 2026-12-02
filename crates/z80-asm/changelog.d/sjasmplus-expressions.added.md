- **SjASMPlus expressions have SjASMPlus's meaning.** Under the SjASMPlus
  profile, values are 32-bit and signed, and true is -1. `!` and `NOT` are
  logical, `>>` shifts arithmetically and `>>>` logically, and `==`, `^`,
  `<?` and `>?` lower. Dividing by zero and literals over 32 bits are
  refused. 89 expressions measured on SjASMPlus 1.24.0 hold the module to
  it. PasmoNext's lowering is unchanged. On Asm198x's SjASMPlus gate this
  clears 75 named cases.
