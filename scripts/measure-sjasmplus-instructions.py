"""Measures SjASMPlus 1.24.0's instructions for the SjASMPlus lowering's tests.

Every combination of the operands below with each mnemonic that SjASMPlus
repeats or expands into fakes is assembled alone, as are the lines in LINES,
and each line's bytes, or `-` where SjASMPlus refused it, is written to
crates/z80-asm/src/lower/sjasmplus/measured-instructions.tsv. The lines in
NEXT are assembled for the Z80N, with --zxnext, into
measured-next-instructions.tsv. Each line is
assembled twice, and the two runs must agree.

Usage: python3 scripts/measure-sjasmplus-instructions.py
Needs SjASMPlus 1.24.0 on the PATH as `sjasmplus`.
"""
import concurrent.futures
import itertools
import os
import subprocess
import sys
import tempfile

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)),
    "../crates/z80-asm/src/lower/sjasmplus/measured-instructions.tsv")
IDENTITY = "SjASMPlus Z80 Cross-Assembler v1.24.0"

BYTES = "a b c d e h l".split()
PAIRS = "bc de hl sp ix iy af".split()
MEMORY = ["(hl)", "(bc)", "(de)", "(ix+5)", "(iy+5)", "(ix)", "(iy)", "(ix-3)"]
VALUES = ["5", "(1234)"]
OPERANDS = BYTES + PAIRS + MEMORY + VALUES
TWO = ["ld", "ldi", "ldd", "add", "adc", "sub", "sbc"]
ONE = ["rl", "rr", "rlc", "rrc", "sla", "sll", "sli", "sra", "srl", "add", "adc",
    "sub", "sbc", "inc", "dec", "push", "pop", "ex"]

LINES = [
    # Repeats, and where there are none.
    "and b,c", "or b,c", "xor b,c", "cp b,c", "sub a,b", "and a,b", "cp a,b",
    "sub b,c,d", "inc b,c", "inc bc,de,(hl)", "dec (ix+1),b", "push af,bc",
    "pop af,bc", "push ix,iy", "rl b,c", "rlc b,c", "sla b,c", "srl b,(hl)",
    "rl bc,de", "add a,b,c", "add a,b,a,c", "adc a,b,c", "sbc a,b,c",
    "sbc a,b,a,c", "add hl,bc,de", "adc hl,bc,de", "sub hl,bc,de",
    "add de,bc,hl", "jp 1,2", "jp z,1,2", "jp (hl),1", "jr 0,0", "jr z,0,0",
    "call 1,2", "call z,1,2", "djnz 0,0", "rst 0,8", "ret z", "ret z,nz",
    "bit 1,b,2,c", "set 1,b,2,c", "res 1,b,2,c", "set 1,b,c",
    "set 1,(ix+1),b", "res 0,(iy+2),c", "ld a,b,c", "ld bc,de,hl",
    "ldi a,(hl),b", "ex de,hl,af", "ex (sp),hl,de", "im 1,2", "out (c),a,b",
    "in a,(c),b", "neg a", "nop 1",
    # Aliases.
    "ex af", "ex af,af'", "ex af,af", "sli c", "SLI b", "sli (hl)",
    "ld b,xh", "ld b,hx", "ld b,ixh", "ld b,lx", "ld b,xl", "ld b,ixl",
    "ld b,yh", "ld b,hy", "ld b,iyh", "ld b,ly", "ld b,yl", "ld b,iyl",
    "ld b,IXH", "ld b,XH", "ld lx,a", "ld a,HY",
    # Brackets, and ports.
    "ld a,[hl]", "ld a,[1234]", "jp [hl]", "ld [ix+1],a", "ld bc,[ix+5]",
    "out [c],a", "in a,[c]", "out [5],a", "in a,[5]", "ld a,[5]+1",
    # Parentheses: an address only when they enclose the whole operand.
    "ld a,(1+2)*3", "ld a,(5)+1", "ld b,(5)+1", "ld hl,(5)+1", "ld hl,(5)",
    "ld hl,((5))", "ld a,((5))", "ld a,(5)", "ld b,(5)", "add a,(5)",
    "cp (5)", "jp (5)", "ld (5),a", "out (5),a", "in a,(5)", "push (5)",
    "ld (hl),(5)", "ld bc,(5)", "ld sp,(5)", "ld a,(ix)+1",
    # Displacements.
    "ld a,(ix-3+1)", "ld a,(ix+(-3)+1)", "ld a,(ix-3-1)", "ld a,(ix+2*3)",
    "ld a,(ix-2*3)", "ld a,(ix+(2))", "ld bc,(ix-128)", "ld bc,(ix+127)",
    # Fake loads at their edges.
    "ld hl,ix", "ld ix,hl", "ld ix,iy", "ld ix,ix", "ld de,ix", "ld sp,ix",
    "ld bc,sp", "ld hl,hl", "ld hl,(hl)", "ld ix,(hl)", "ld (hl),hl",
    "ld (ix+1),ix", "ld hl,(ix+1)", "ldi hl,(hl)", "ldi (hl),hl", "ldi",
    "ldi a,b", "ldi bc", "ldi 5", "ldi (hl)", "ldi a", "ldd hl,de",
    "LD HL,DE", "LDI A,(HL)", "sla hl", "sla de",
    # The undocumented indexed forms that copy into a register.
    "rlc (ix+1),b", "rrc (iy-2),c", "rl (ix+1),c", "rr (ix),d", "sla (ix+1),e",
    "sra (ix+1),h", "sll (ix+1),b", "sli (iy+2),a", "srl (ix+1),e",
    "rl (ix+1),c,b", "set 1,(ix+1),b", "res 0,(iy+2),c", "res 7,(ix-1),a",
    "set 8,(ix+1),b", "set 1,(ix+1),(hl)", "set 1,(ix+1),b,2,c",
    "bit 1,(ix+1),b", "set 1+1,(ix+1),l",
    # Jumps to a value in parentheses.
    "jp (5)", "jp z,(5)", "jp (1+1)", "jp [5]", "call (5)", "jp (hl)",
    "jp [hl]", "jp (ix)", "ex af,AF", "EX AF",
    # `ldi` and `ldd` read a register they have no fake for alone, as the
    # plain instruction, then go on after a comma.
    "ldd bc", "ldd hl", "ldd sp", "ldd af", "ldd i", "ldd r", "ldd ixh",
    "ldd xh", "ldd LY", "ldi sp", "ldi ix", "ldi af", "ldi I", "ldi hx",
    "ldi hl", "ldd sp,sp,sp", "ldd bc,(hl),a", "ldi sp,(hl),a",
    "ldi a,(hl),b,(hl)", "ldd bc,a", "ldd bc,5", "ldd 5", "ldd af'",
    "ldd sp,ixh", "ldi sp,bc", "ldd sp,a,b", "ldd (bc),a,sp", "ldi ix,(ix+1)",
    # A bit number, `rst` address and `im` mode are cut to a byte, with a
    # warning, before they are checked.
    "bit 32768,(hl)", "bit 32768,e", "res 256,b", "res 32768,c", "bit 256,e",
    "bit 264,e", "set 7+256,(hl)", "bit -1,e", "bit 8,e", "rst 65536",
    "rst 256", "rst 264", "rst $108", "rst -1", "rst 72", "im 256", "im 258",
    "im 3",
    # After an indexed operand, a copy goes only into a register.
    "srl (ix+5),(ix+5)", "srl (ix+5),(iy+1)", "rl (ix+5),5", "rl (ix+5),(hl)",
    "rl (ix+5),b,c", "set 1,(ix+5),(ix+5)", "set 1,(ix+5),2,(hl)",
    "set 1,(ix+5),b,2,(hl)", "bit 1,(ix+5),2,(hl)",
    # `add`, `adc` and `sbc` start over after each instruction.
    "add hl,bc,a,b", "add hl,bc,hl,de", "add hl,bc,a", "adc hl,bc,a,1",
    "adc hl,bc,b", "sbc hl,de,1", "add ix,bc,1", "add a,b,hl,de",
]

# Lines for the Z80N, assembled with --zxnext.
NEXT_OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)),
    "../crates/z80-asm/src/lower/sjasmplus/measured-next-instructions.tsv")
NEXT = [
    # Values past a width's range are cut down; others are not checked
    # against PasmoNext's rules for what may start them.
    "add hl,-32769", "add hl,65536", "add hl,-65537", "add de,-1",
    "nextreg $12,-1", "nextreg $12,-129", "nextreg $12,-32769",
    "nextreg -1,$12", "nextreg -1,a", "nextreg -129,a", "nextreg -32769,a",
    "nextreg 300,1", "push -1", "push -129", "push -32769", "push 70000",
    "push -70000", "push 5", "test -1", "test -129", "test -32769",
    "test 1000", "test 1,2",
    # Operands after the first instruction.
    "add hl,a,a", "add hl,a,b,c", "add bc,$1234,$1234", "add bc,a,a,b",
    "add de,a,1", "add bc,a,b", "add hl,$1234,b",
    # `mirror`.
    "mirror", "mirror a", "mirror de", "mirror a,a",
]


def fail(message):
    sys.exit(f"measure-sjasmplus-instructions: {message}")


def written(line, next_cpu=False):
    """The bytes SjASMPlus writes for `line`, as hex, or `-` if it refuses it."""
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, "m.asm"), "w", encoding="utf-8") as f:
            f.write(f" {line}\n")
        cpu = ["--zxnext"] if next_cpu else []
        result = subprocess.run(["sjasmplus", *cpu, "--nologo", "--msg=err", "--raw=m.bin",
            "m.asm"], cwd=tmp, capture_output=True)
        if result.returncode != 0:
            return "-"
        with open(os.path.join(tmp, "m.bin"), "rb") as f:
            return f.read().hex()


def measured(line, next_cpu=False):
    first = written(line, next_cpu)
    if first != written(line, next_cpu):
        fail(f"{line}: two runs differ")
    return line, first


def write(path, rows, cpu):
    with open(path, "w", encoding="utf-8") as f:
        f.write(f"# Lines assembled alone on SjASMPlus 1.24.0{cpu}, each with the bytes\n"
                "# it wrote or - where it refused it. Written by\n"
                "# scripts/measure-sjasmplus-instructions.py; do not edit by hand.\n")
        for line, hex_bytes in rows:
            f.write(f"{line}\t{hex_bytes}\n")
    accepted = sum(1 for _, b in rows if b != "-")
    print(f"{len(rows)} lines measured{cpu}, {accepted} accepted")


def main():
    version = subprocess.run(["sjasmplus", "--version"], capture_output=True, text=True)
    if IDENTITY not in version.stdout + version.stderr:
        fail(f"`sjasmplus --version` is not {IDENTITY}")
    lines = list(LINES)
    lines += [f"{m} {x},{y}" for m in TWO for x, y in itertools.product(OPERANDS, OPERANDS)]
    lines += [f"{m} {x}" for m in ONE for x in OPERANDS]
    lines = list(dict.fromkeys(lines))
    with concurrent.futures.ThreadPoolExecutor(16) as pool:
        rows = list(pool.map(measured, lines))
        next_rows = list(pool.map(lambda line: measured(line, True), NEXT))
    write(OUT, rows, "")
    write(NEXT_OUT, next_rows, " for the Z80N")


if __name__ == "__main__":
    main()
