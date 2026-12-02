"""Records SjASMPlus 1.24.0's listings of Asm198x's SjASMPlus verdict sources.

Every source Asm198x's verdicts record SjASMPlus 1.24.0 accepting is
assembled again with --lst and --sym, and the source, listing and symbol
table are written to crates/z80-asm/tests/data/sjasmplus/, with cases.tsv
naming each and manifest.json saying where they came from and how many of
each suite and outcome there are. The test that compares the runner with
the listings, crates/z80-asm/tests/sjasmplus_listings.rs, reads them.

Each case must reproduce its verdict, its bytes or the SHA-256 of its
output, or the script stops: a listing is only evidence if it is the same
assembly the verdict recorded. Each is assembled twice, and the two runs
must agree.

Curriculum verdicts hold only a key into code198x/code-samples, so the
programs are read from a checkout of it, each checked against the SHA-256
in its key. Gloaming, The Long Night and Shadowkeep are left out, as those
courses are defunct; the manifest counts them. code-samples is MIT-licensed, and its
licence is copied beside the programs.

Usage: python3 record-sjasmplus-listings.py <asm198x checkout> <code-samples checkout>
Needs SjASMPlus 1.24.0 on the PATH as `sjasmplus`. Replaces what it wrote
before, and leaves the directory's README.md alone.
"""
import collections
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)),
    "../crates/z80-asm/tests/data/sjasmplus")
VERDICTS = ["crates/asm198x/tests/verdicts/z80.ndjson",
    "crates/asm198x/tests/verdicts/z80n.ndjson"]
IDENTITY = "SjASMPlus Z80 Cross-Assembler v1.24.0"
LEFT_OUT = ["gloaming", "the-long-night", "shadowkeep"]


def fail(message):
    sys.exit(f"record-sjasmplus-listings: {message}")


def git_head(path):
    return subprocess.run(["git", "-C", path, "rev-parse", "HEAD"],
        capture_output=True, text=True, check=True).stdout.strip()


def identity():
    run = subprocess.run(["sjasmplus", "--version"], capture_output=True, text=True)
    line = next((l for l in (run.stdout + run.stderr).splitlines() if IDENTITY in l), None)
    if line is None:
        fail(f"`sjasmplus --version` is not {IDENTITY}")
    return line.strip()


def assemble(name, source, z80n):
    """Assembles `source` as `name`, and returns its exit status, output,
    listing and symbol table."""
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, name), "wb") as f:
            f.write(source)
        args = ["sjasmplus", "--nologo", "--msg=none", "--raw=out.bin",
            "--lst=out.lst", "--sym=out.sym"]
        if z80n:
            args.append("--zxnext")
        run = subprocess.run(args + [name], cwd=tmp, capture_output=True)
        read = lambda p: open(os.path.join(tmp, p), "rb").read() \
            if os.path.exists(os.path.join(tmp, p)) else b""
        return run.returncode, read("out.bin"), read("out.lst"), read("out.sym")


def main():
    if len(sys.argv) != 3:
        fail(__doc__.split("Usage: ")[1].split("\n")[0])
    asm198x, samples = sys.argv[1], sys.argv[2]
    tool = identity()
    cases, counts, left_out = [], collections.Counter(), collections.Counter()
    for path in VERDICTS:
        for line in open(os.path.join(asm198x, path)):
            r = json.loads(line)
            if r.get("dialect") != "sjasmplus" or r["outcome"] not in ("bytes", "digest"):
                continue
            if r["suite"] == "curriculum":
                key, _, sha = r["source"].partition("@")
                file = key.split("#")[0].removeprefix("code-samples/")
                course = file.split("/")[2]
                if course in LEFT_OUT:
                    left_out[f"curriculum/{course}"] += 1
                    continue
                source = open(os.path.join(samples, file), "rb").read()
                if hashlib.sha256(source).hexdigest() != sha:
                    fail(f"{file} does not match its verdict's key; check out code-samples at {sha}")
                name = "curriculum/" + "/".join(file.split("/")[2:])
            else:
                source = r["source"].encode()
                name = None
            cases.append((r, name, source))
    numbered = collections.Counter()
    for old in ("form", "fuzz", "probe", "curriculum"):
        shutil.rmtree(os.path.join(OUT, old), ignore_errors=True)
    rows = []
    for r, name, source in cases:
        if name is None:
            numbered[r["suite"]] += 1
            name = f"{r['suite']}/{numbered[r['suite']]:04}.asm"
        z80n = r["cpu"] == "Z80N"
        base = os.path.basename(name)
        first = assemble(base, source, z80n)
        if first != assemble(base, source, z80n):
            fail(f"{name}: two runs differ")
        status, raw, lst, sym = first
        if status != 0:
            fail(f"{name}: SjASMPlus refused it, where its verdict accepted it")
        if r["outcome"] == "bytes" and raw.hex().upper() != r["hex"]:
            fail(f"{name}: SjASMPlus wrote {raw.hex().upper()}, not the verdict's {r['hex']}")
        if r["outcome"] == "digest" and hashlib.sha256(raw).hexdigest() != r["digest"]:
            fail(f"{name}: SjASMPlus's output does not match the verdict's digest")
        stem = os.path.join(OUT, name.removesuffix(".asm"))
        os.makedirs(os.path.dirname(stem), exist_ok=True)
        for ext, data in ((".asm", source), (".lst", lst), (".sym", sym)):
            with open(stem + ext, "wb") as f:
                f.write(data)
        counts[f"{r['suite']}/{r['outcome']}"] += 1
        rows.append((name, r["suite"], r["cpu"], r["outcome"], r["case"]))
    shutil.copy(os.path.join(samples, "LICENSE"), os.path.join(OUT, "curriculum/LICENSE"))
    with open(os.path.join(OUT, "cases.tsv"), "w") as f:
        f.write("file\tsuite\tcpu\toutcome\tcase\n")
        for row in sorted(rows):
            f.write("\t".join(row) + "\n")
    manifest = {
        "sjasmplus": tool,
        "asm198x": git_head(asm198x),
        "code_samples": git_head(samples),
        "counts": dict(sorted(counts.items())),
        "left_out": dict(sorted(left_out.items())),
    }
    with open(os.path.join(OUT, "manifest.json"), "w") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    print(json.dumps(manifest, indent=2))


if __name__ == "__main__":
    main()
