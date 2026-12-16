#!/usr/bin/env python3
"""Memory index gate.

Two rules, both about keeping the on-demand ledgers navigable:

1. An ACTIVE memory ledger above 100 KiB must carry a generated index block
   (`<!-- BEGIN:memory-index ... -->` ... `<!-- END:memory-index -->`); a file
   that big cannot be read whole, so it needs a table of contents.
2. When the block is present, its data-row count must equal the file's `## `
   heading count. A stale index is worse than no index: it sends the reader to
   the wrong section.

Archived ledgers (`*-archived*.md`) are exempt: they are append-only history,
never read whole.

This gate never writes; regenerate an index with the same shape the repo uses
(`| ID | Section |`, one row per heading).
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MEM = os.path.join(ROOT, ".agents", "memorys")
BEGIN = "<!-- BEGIN:memory-index"
END = "<!-- END:memory-index -->"
LIMIT = 100 * 1024
SECTION_ID = re.compile(r"^## (PIT-\d+|D\d+|C\d+)\b", re.M)
DUP_ALLOW = re.compile(r"<!--\s*duplicate-id-allow:\s*([^>]+?)-->")


def main():
    if not os.path.isdir(MEM):
        print("MEMORY-INDEX - (no memorys dir)")
        return 0
    fails = []
    checked = 0
    for name in sorted(os.listdir(MEM)):
        if not name.endswith(".md") or "archived" in name:
            continue
        path = os.path.join(MEM, name)
        text = open(path, encoding="utf-8").read()
        size = len(text.encode())
        has_block = BEGIN in text and END in text
        allowed = set()
        for match in DUP_ALLOW.finditer(text):
            allowed.update(item.strip() for item in match.group(1).split(",") if item.strip())
        ids = SECTION_ID.findall(text)
        dups = sorted({item for item in ids if ids.count(item) > 1 and item not in allowed})
        if dups:
            fails.append("%s: duplicate section IDs %s (declare explicit alias with "
                         "<!-- duplicate-id-allow: ... -->)" % (name, ", ".join(dups)))
        if size > LIMIT and not has_block:
            fails.append("%s: %d B over %d and no memory-index block" % (name, size, LIMIT))
            continue
        if not has_block:
            continue
        block = text[text.index(BEGIN):text.index(END)]
        rows = [line for line in block.split("\n")
                if line.startswith("| ") and not line.startswith("| ID |")]
        heads = len(re.findall(r"^## ", text, re.M))
        checked += 1
        if len(rows) != heads:
            fails.append("%s: index rows %d != sections %d (stale index)" % (name, len(rows), heads))
    for f in fails:
        print("MEMORY-INDEX ✗ " + f)
    if fails:
        print("MEMORY-INDEX ✗ %d problem(s)" % len(fails))
        return 1
    print("MEMORY-INDEX ✓ %d indexed ledger(s) consistent" % checked)
    return 0


if __name__ == "__main__":
    sys.exit(main())