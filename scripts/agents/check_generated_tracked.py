#!/usr/bin/env python3
"""Generated-path invariant: each host projection is tracked XOR ignored.

The ``generated`` list in targets.json was documentation with no reader and it
drifted twice (a projection both tracked and ignored; a list entry that no
longer matched reality). The host declarations are the single source, so this
gate derives the projection set from them and enforces the two failure modes:

  tracked AND ignored -> a later `git rm --cached` silently drops the file;
  neither             -> the path shows up as untracked noise after every sync.
"""
import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
FIELDS = ("file", "agents_target", "skills_target", "rules_target", "constraints_target")


def _git(root, *args):
    return subprocess.run(["git", "-C", root] + list(args),
                          capture_output=True, text=True)


def generated_paths(cfg):
    paths = set()
    for host in cfg.get("hosts", []):
        if not host.get("enabled", True):
            continue
        surfaces = host.get("surfaces", [])
        for field in FIELDS:
            value = host.get(field)
            if not value:
                continue
            if field in ("agents_target", "skills_target", "rules_target"):
                if field.replace("_target", "") not in surfaces:
                    continue
            elif field == "constraints_target" and "constraints" not in surfaces:
                continue
            paths.add(value.rstrip("/"))
    return sorted(paths)


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=ROOT)
    parser.add_argument("--targets", default=None)
    args = parser.parse_args(argv)
    root = os.path.abspath(args.root)
    targets = args.targets or os.path.join(root, ".agents", "targets.json")
    try:
        cfg = json.load(open(targets, encoding="utf-8"))
    except (IOError, ValueError) as exc:
        print("GENERATED-TRACKED ✗ unreadable %s: %s" % (targets, exc))
        return 1

    paths = generated_paths(cfg)
    bad = 0
    for path in paths:
        tracked = bool(_git(root, "ls-files", "--", path).stdout.strip())
        ignored = any(
            _git(root, "check-ignore", "--no-index", "-q", "--", probe).returncode == 0
            for probe in (path, path + "/x")
        )
        if tracked and ignored:
            print(" [ FIX ] %s (tracked and ignored)" % path)
            bad += 1
        elif not tracked and not ignored:
            print(" [ FIX ] %s (neither tracked nor ignored)" % path)
            bad += 1
    print("GENERATED-TRACKED %s %d path(s) from %s"
          % ("✗" if bad else "✓", len(paths), os.path.relpath(targets, root)))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))