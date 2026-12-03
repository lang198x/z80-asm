"""Measures expressions and data on SjASMPlus 1.24.0 for the SjASMPlus
lowering's tests.

Each expression is assembled alone as `dd <expression>` with --raw, and its
32-bit value, read as signed, or its refusal, is recorded. Each data line is
assembled alone, and the bytes it wrote, or its refusal, are recorded. Each
warned line is assembled alone, and its warnings are recorded. All three go
to crates/z80-asm/src/measured_sjasmplus.rs. Each is assembled twice, and
the two runs must agree.

Usage: python3 scripts/measure-sjasmplus-expressions.py
Needs SjASMPlus 1.24.0 on the PATH as `sjasmplus`.
"""
import json
import os
import re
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
    # Both sides are read, so the side that decides nothing can still fail.
    "0 && (1/0)", "1 || (1/0)", "(1/0) && 0", "0 && undefined", "1 || undefined",
    "5 & 3", "5 | 2", "5 ^ 3", "5 xor 3", "2 and 1", "5 or 2",
    "1 | 2 & 3", "1 ^ 3 & 1", "6 & 3 | 8", "1 | 6 ^ 3",
    # Smaller and larger.
    "2 <? 3", "2 >? 3", "-2 <? 1", "1 <? 2 <? 0", "3 >? 1 + 4",
    # Bytes.
    "low $1234", "high $1234", "low -1", "high -1", "low $1234 + 1",
    "high $1234 + 1",
    # Not SjASMPlus's.
    "1 ? 2 : 3", "2 eq 2", "1 lt 2",
    # Strings: their bytes, packed big-endian, the last four kept.
    r"'a'", r'"a"', r"'ab'", r'"ab"', r"'abc'", r"'abcd'", r"'abcde'", r"''",
    r'""', r"'é'", r'"é"', r"'😀'", r"'a' + 1", r"'ab' + 1", r"'it''s'",
    r"""'"'""", r'''"\'"''', r'"\n"', r"'\n'", r'"\q"', r"'\q'", r'"\\"',
    r'"\x41"', r'"\N"', r'"\e"',
]

DATA = [
    r'db "ab"', r"db 'ab'", r'db "a" + 1', r"db 'a' + 1", r'db 1, "ab", 2',
    r'db "ab", "cd"', r'db "ab" + 1', r'db ""', r"db ''", r'db 1, ""',
    r'db "", 1', r'db "é"', r"db 'é'", r'db "é" + 1', r'db "😀"',
    r"db 'it''s'", r'db "it""s"', r"""db 'a"b'""", r'''db "a'b"''',
    r'db "a\q"', r"db 'a\q'", r'db "\x41"', r'db "\é"',
    r'db "\0\a\b\d\e\f\n\r\t\v"', r'db "\N\T"', r'db "\\"', r'db "\""',
    r'db "a\ ;b", 7', 'db "a\\', r"db 'a", r'defb "ab"', r'defm "ab"',
    r'dw "ab"', r"dw 'ab'", r"dw 'a'", r'dw "é"', r'dw "abc"', r"dw 'abcde'",
    r'dw ""', r'dw "\n"',
    # Step 3a: every data word, with a leading dot too.
    'db 1,2', 'defb 1', 'dm "ab"', 'defm "a"', 'dm 1', 'byte "ab"', '.db 1',
    '.byte 1', '.defb 1', '.dm "a"', '.defm 1', 'db 256,-257', 'db -256',
    'db 255', 'db 1,', 'db', 'db 1,,2', 'db "ab"+1', 'db "a",',
    'dw 1,-1', 'word "ab"', 'dw 65536', 'dw -65537', '.dw 1', '.word 1',
    '.defw 1', 'dw', 'dw 1,,2',
    'dd 1,-1', 'dword 2', 'defd 3', 'dd "abcd"', 'dd $7FFFFFFF', 'dd -1',
    '.dd 1', '.dword 1', '.defd 1', 'dd', 'dd 1,',
    'd24 $123456,-1', 'd24 $1000000', 'd24 -16777217', 'd24 "abc"',
    '.d24 1', 'd24',
    'dc "ab",1', 'dc "a"', "dc 'a'", "dc 'ab'", 'dc "a"+1', 'dc 1,"ab",2',
    'dc ""', '.dc "ab"',
    'dz "ab",1', 'dz ""', 'dz', 'dz 1', '.dz "a"',
    'abyte 1 "ab",2', 'abyte 200 100', 'abyte 1 300', 'abyte 300 1',
    'abyte 1 "a"+1', 'abyte 1', 'abyte -1 1', 'abyte 1 -1', 'abyte 1 -1 2', 'abyte 1+1 1', '.abyte 1 1',
    'abytec 1 "ab"', 'abytec 0 "a"', "abytec 0 'a'", '.abytec 0 "ab"',
    'abytez 1 "ab"', '.abytez 0 1',
    'dh "0102 0a"', 'dh "01","02"', 'dh "1"', 'dh "1 2"', 'dh "0g"', 'dh 0102',
    'dh ""', 'defh "ff"', 'hex "12"', '.dh "01"',
    'dg "#.#.#.#."', 'dg "-x-x-x-x"', 'dg "#.#"', 'dg "11111111","0"',
    'dg ########', 'dg 1111 0000', 'dg "________ ########"', 'defg "........"',
    '.dg "########"',
    'block 3,1,2', 'block 2,1,2,3', 'block 0', 'block 2', 'ds 3,"ab"',
    'ds 2,300', 'defs 2', 'ds 2,1', 'block 1,,2', 'ds', '.ds 1', '.block 2',
    '.defs 1,5', 'ds 1+1,2',
]

# Lines SjASMPlus accepts with warnings about their quoted literals, written
# as they stand in the source. None also gives the value-truncated warning,
# which is not about literals, and none uses `DD`, which Lang198x's path does
# not lower yet: `EQU` holds a 32-bit value instead.
WARNINGS = [
    ' dw ""', ' dw 1,""', " dw ''", ' db "",1', ' db 1,""', " db '',1",
    ' ld a,""', 'x equ ""', 'x equ "abcde"', "x equ 'abcde'", 'x equ "abcd"',
    ' db "abcde"', 'x equ "zzzzz"', r'x equ "\0\0\0\0a"',
    r'x equ "a\0\0\0\0"', r' db "a\qb"', r' db "a\xb"', r' dw "\q"',
    r' db "\Q"', r' db "\q\z", "\y" ; c', r" db '\q'", ' db 2,"" ; c',
    'x equ "abcde" ; c', 'x equ "abcde"+1', ' db "ab",""',
    'x equ "abcde"+""',
    # A bit number, `rst` address or `im` mode is cut to a byte first.
    ' bit 256,e', ' set 7+256,(hl)', ' rst 264', ' im 258', ' res -512,b',
    ' bit 32768,(hl)',
    # `ABYTE` checks its offset and each value, not the sums it writes;
    # `BLOCK` drops bytes past its count.
    ' abyte 1 300', ' abyte 300 1', ' abytez 1 300', ' block 2,1,2,3',
    ' ds 1,1,2',
]

# The instructions whose value-truncated warnings lowering gives. The
# engine gives those for operands and data, which lowering leaves alone.
READ_AS_BYTE = {"bit", "res", "set", "rst", "im", "abyte", "abytec", "abytez"}


def fail(message):
    sys.exit(f"measure-sjasmplus-expressions: {message}")


def written(line):
    """The bytes SjASMPlus writes for `line`, or None if it refuses it."""
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, "m.asm"), "w", encoding="utf-8") as f:
            f.write(f" {line}\n")
        result = subprocess.run(["sjasmplus", "--nologo", "--msg=err", "--raw=m.bin", "m.asm"],
            cwd=tmp, capture_output=True)
        if result.returncode != 0:
            return None
        with open(os.path.join(tmp, "m.bin"), "rb") as f:
            return f.read()


def warned(line):
    """The warnings SjASMPlus gives for `line`, each without its location,
    or None if it refuses the line."""
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, "m.asm"), "w", encoding="utf-8") as f:
            f.write(f"{line}\n")
        result = subprocess.run(["sjasmplus", "--nologo", "--msg=war", "--raw=m.bin", "m.asm"],
            cwd=tmp, capture_output=True, text=True)
        if result.returncode != 0:
            return None
        found = []
        for text in result.stdout.splitlines() + result.stderr.splitlines():
            match = re.match(r"m\.asm\(1\): warning(?:\[\w+\])?: (.*)$", text)
            if match:
                found.append(match.group(1))
        return found


def run(expression):
    data = written(f"dd {expression}")
    if data is None:
        return None
    value = int.from_bytes(data, "little")
    return value - (1 << 32) if value & 0x80000000 else value


def rust(text):
    """`text` as a Rust string literal."""
    return json.dumps(text, ensure_ascii=False)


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
        rows.append(f"    ({rust(expression)}, {shown}),")
    data_rows = []
    for line in DATA:
        data = written(line)
        if data != written(line):
            fail(f"{line}: two runs differ")
        shown = "None" if data is None else f"Some({rust(data.hex())})"
        data_rows.append(f"    ({rust(line)}, {shown}),")
    warning_rows = []
    for line in WARNINGS:
        found = warned(line)
        if found != warned(line):
            fail(f"{line}: two runs differ")
        if found is None:
            fail(f"{line}: refused")
        truncates = any("truncated to 16bit" in w or "truncated to 8bit" in w for w in found)
        if truncates and line.split()[0] not in READ_AS_BYTE:
            fail(f"{line}: gives the value-truncated warning")
        shown = ", ".join(rust(w) for w in found)
        warning_rows.append(f"    ({rust(line)}, &[{shown}]),")
    with open(OUT, "w") as f:
        f.write("//! Expressions measured on SjASMPlus 1.24.0, each assembled alone as\n"
                "//! `dd <expression>`, and data lines, each assembled alone. Written by\n"
                "//! `scripts/measure-sjasmplus-expressions.py`; do not edit by hand.\n\n"
                "/// Each expression with its 32-bit value, read as signed, or `None`\n"
                "/// where SjASMPlus refused it.\n"
                "pub(crate) const SJASMPLUS_EXPRESSIONS: &[(&str, Option<i32>)] = &[\n")
        f.write("\n".join(rows) + "\n];\n\n"
                "/// Each data line with the bytes it wrote, in hex, or `None` where\n"
                "/// SjASMPlus refused it.\n"
                "pub(crate) const SJASMPLUS_DATA: &[(&str, Option<&str>)] = &[\n")
        f.write("\n".join(data_rows) + "\n];\n\n"
                "/// Each line, as it stands in the source, with the warnings SjASMPlus\n"
                "/// gave for it, without their locations or warning IDs.\n"
                "pub(crate) const SJASMPLUS_WARNINGS: &[(&str, &[&str])] = &[\n")
        f.write("\n".join(warning_rows) + "\n];\n")
    print(f"{len(rows)} expressions, {len(data_rows)} data lines and "
          f"{len(warning_rows)} warned lines measured")


if __name__ == "__main__":
    main()
