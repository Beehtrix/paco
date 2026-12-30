#!/usr/bin/env python3
"""Catch documentation drifting toward another language's syntax.

Reads docs/consistency-rules.toml and greps every tracked Markdown file (and the
EBNF grammar) for spellings that are not Paco. Deliberately dumb and syntactic:
it is grep with an exception list, not a prose linter.

Also checks RFC citations in every tracked text file against docs/design/rfcs.txt,
the list of files in pacolang/rfcs `text/` (add a line when an RFC is added).

Exit 0 when clean, 1 with file:line for every violation.
"""
import re
import subprocess
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:
    print("needs Python 3.11+ (tomllib)", file=sys.stderr)
    sys.exit(2)

ROOT = Path(__file__).resolve().parent.parent
RULES = ROOT / "docs" / "consistency-rules.toml"
SCANNED_SUFFIXES = {".md", ".ebnf"}

RFC_LIST = ROOT / "docs" / "design" / "rfcs.txt"
CONTEXT = "context.md"
RFC_SUFFIXES = SCANNED_SUFFIXES | {".toml", ".yml", ".rs", ".paco", ".py", ".sh"}
RFC_FILE = re.compile(r"rfcs/blob/main/text/([\w.-]*)")
# Paco's RFCs start at 0001; `RFC 2119` and other IETF numbers are not ours.
RFC_MENTION = re.compile(r"\bRFC[\s/#*]+(0\d{3})\b")
RFC_LINK = re.compile(r"\[RFC (0\d{3})[^\]]*\]\([^)]*rfcs/blob/main/text/(\d{4})-")


def tracked_files(suffixes=SCANNED_SUFFIXES):
    out = subprocess.run(
        ["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout.split()
    for rel in out:
        if Path(rel).suffix in suffixes and not rel.startswith("openspec/changes/archive/"):
            yield rel


def rfc_violations():
    """Links to RFC files that don't exist, RFC numbers that don't exist or have
    no "Settled" row, and links whose text names another RFC than their target."""
    files = set(RFC_LIST.read_text().split())
    numbers = {name[:4] for name in files}
    settled = (ROOT / CONTEXT).read_text(encoding="utf-8").split("## Open")[0]
    rows = {m.group(1) for m in RFC_LINK.finditer(settled)}

    for rel in tracked_files(RFC_SUFFIXES):
        if rel == "scripts/check_docs_consistency.py":
            continue
        text = (ROOT / rel).read_text(encoding="utf-8", errors="replace")

        def at(match):
            return rel, text.count("\n", 0, match.start()) + 1

        for m in RFC_FILE.finditer(text):
            if m.group(1) not in files:
                yield *at(m), f"no RFC file named {m.group(1)!r} in docs/design/rfcs.txt"
        for m in RFC_MENTION.finditer(text):
            if m.group(1) not in numbers:
                yield *at(m), f"RFC {m.group(1)} does not exist"
            elif m.group(1) not in rows:
                yield *at(m), f"RFC {m.group(1)} has no row in {CONTEXT}'s Settled table"
        for m in RFC_LINK.finditer(text):
            if m.group(1) != m.group(2):
                yield *at(m), f"the text says RFC {m.group(1)}, the link goes to RFC {m.group(2)}"


def main() -> int:
    rules = tomllib.loads(RULES.read_text())["rule"]
    compiled = [
        (r["id"], re.compile(r["forbidden"]), r["canonical"], r["message"],
         set(r.get("except_in", [])))
        for r in rules
    ]

    violations = []
    for rel in tracked_files():
        # The rules file names the forbidden spellings; scanning it finds itself.
        if rel in ("docs/consistency-rules.toml", "scripts/check_docs_consistency.py"):
            continue
        text = (ROOT / rel).read_text(encoding="utf-8", errors="replace")
        lines = text.splitlines()
        for lineno, line in enumerate(lines, 1):
            # A line may opt out, for prose that must SHOW the forbidden spelling
            # in order to say it is forbidden:
            #   <!-- consistency-ignore: selective-import -->
            prev = lines[lineno - 2] if lineno >= 2 else ""
            ignored = set()
            for src in (line, prev):
                if "consistency-ignore:" in src:
                    tail = src.split("consistency-ignore:", 1)[1]
                    tail = tail.replace("-->", "").replace("*)", "")
                    ignored.update(t.strip() for t in tail.split(","))
            for rid, pattern, canonical, message, excepted in compiled:
                if rel in excepted or rid in ignored:
                    continue
                m = pattern.search(line)
                if m:
                    violations.append((rel, lineno, rid, m.group(0), canonical, message))

    rfcs = list(rfc_violations())
    for rel, lineno, message in rfcs:
        print(f"{rel}:{lineno}: [rfc-reference] {message}")

    if not violations and not rfcs:
        n = sum(1 for _ in tracked_files())
        print(f"docs-consistency: clean ({n} files, {len(compiled)} rules)")
        return 0

    print(f"docs-consistency: {len(violations) + len(rfcs)} violation(s)\n")
    for rel, lineno, rid, found, canonical, message in violations:
        print(f"{rel}:{lineno}: [{rid}] found {found!r}")
        print(f"    canonical: {canonical}")
        print(f"    {message}\n")
    return 1


if __name__ == "__main__":
    sys.exit(main())
