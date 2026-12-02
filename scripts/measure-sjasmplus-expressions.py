"""Measures expressions on SjASMPlus 1.24.0 for the SjASMPlus lowering's tests.

Each expression is assembled alone as `dd <expression>` with --raw, and its
32-bit value, read as signed, or its refusal, is written to
crates/z80-asm/src/measured_sjasmplus.rs. Each is assembled twice, and the
two runs must agree.

Usage: python3 scripts/measure-sjasmplus-expressions.py
Needs SjASMPlus 1.24.0 on the PATH as `sjasmplus`.
"""
import os
import subprocess
import sys
import tempfile

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)),
    "../crates/z80-asm/src/measured_sjasmplus.rs")
IDENTITY = "SjASMPlus Z80 Cross-Assembler v1.24.0"

EXPRESSIONS = [
    # Arithmetic, in 32 bits, signed.
    "1 + 2 * 3", "2 * 3 + 1", "8 - 2 - 1", "16 / 4 / 2", "-7 / 2", "-7 % 2",
    "7 mod 4", "2 * 7 % 4", "-2 * -3", "1 - 2", "$7FFFFFFF + 1",
    "$80000000 * 2", "$FFFF * $FFFF", "-$80000000", "$80000000 / 2",
    "7 / 0", "7 % 0", "7 mod 0",
    # Literals at the 32-bit edge.
    "$FFFFFFFF", "4294967295", "%11111111111111111111111111111111",
    "$100000000", "4294967296",
    # Shifts: arithmetic, logical, and the count modulo 32.
    "1 << 2 + 1", "1 + 1 << 2", "16 >> 1 + 1", "1 << 31", "1 << 32",
    "1 << 33", "-1 >> 1", "-5 >> 1", "-1 >>> 1", "-5 >>> 1", "-1 shr 1",
    "5 shr 1", "1 shl 1", "~0 >>> 28", "$80000000 >> 31",
    # Comparisons: signed, true is -1.
    "1 == 1", "1 = 1", "1 != 2", "2 < 3", "3 < 2", "2 <= 2", "3 >= 4",
    "2 > 1", "-1 < 1", "$FFFFFFFF < 1", "$80000000 < 0", "1 < 2 == 1",
    "1 + 2 == 3", "0 == 1 < 2",
    # Logic and bits.
    "!0", "!5", "not 0", "NOT 2", "~0", "~1", "1 && 2", "0 && 1",
    "0 || 3", "0 || 0", "5 && 0 || 1", "1 == 1 && 2", "!0 + 1",
    "5 & 3", "5 | 2", "5 ^ 3", "5 xor 3", "2 and 1", "5 or 2",
    "1 | 2 & 3", "1 ^ 3 & 1", "6 & 3 | 8", "1 | 6 ^ 3",
    # Smaller and larger.
    "2 <? 3", "2 >? 3", "-2 <? 1", "1 <? 2 <? 0", "3 >? 1 + 4",
    # Bytes.
    "low $1234", "high $1234", "low -1", "high -1", "low $1234 + 1",
    "high $1234 + 1",
    # Not SjASMPlus's.
    "1 ? 2 : 3", "2 eq 2", "1 lt 2",
]


def fail(message):
    sys.exit(f"measure-sjasmplus-expressions: {message}")


def run(expression):
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, "m.asm"), "w") as f:
            f.write(f" dd {expression}\n")
        result = subprocess.run(["sjasmplus", "--nologo", "--msg=err", "--raw=m.bin", "m.asm"],
            cwd=tmp, capture_output=True)
        if result.returncode != 0:
            return None
        value = int.from_bytes(open(os.path.join(tmp, "m.bin"), "rb").read(), "little")
        return value - (1 << 32) if value & 0x80000000 else value


def main():
    version = subprocess.run(["sjasmplus", "--version"], capture_output=True, text=True)
    if IDENTITY not in version.stdout + version.stderr:
        fail(f"`sjasmplus --version` is not {IDENTITY}")
    rows = []
    for expression in EXPRESSIONS:
        value = run(expression)
        if value != run(expression):
            fail(f"{expression}: two runs differ")
        shown = "None" if value is None else f"Some({value})"
        rows.append(f"    ({expression!r}, {shown}),".replace("'", '"'))
    with open(OUT, "w") as f:
        f.write("//! Expressions measured on SjASMPlus 1.24.0, each assembled alone as\n"
                "//! `dd <expression>`. Written by\n"
                "//! `scripts/measure-sjasmplus-expressions.py`; do not edit by hand.\n\n"
                "/// Each expression with its 32-bit value, read as signed, or `None`\n"
                "/// where SjASMPlus refused it.\n"
                "pub(crate) const SJASMPLUS_EXPRESSIONS: &[(&str, Option<i32>)] = &[\n")
        f.write("\n".join(rows) + "\n];\n")
    print(f"{len(rows)} expressions measured")


if __name__ == "__main__":
    main()
