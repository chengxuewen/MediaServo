"""Tests for doc-audit full generator/lint fixes (2026-12-16)."""
import contextlib
import io
import os
import tempfile
import unittest

import check_memory_index
import cli
import common
import skill_lint


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


class SkillDescriptionTests(unittest.TestCase):
    def test_folded_scalar_is_joined(self):
        with tempfile.TemporaryDirectory() as root:
            path = os.path.join(root, "SKILL.md")
            write(path, "---\nname: alpha\ndescription: >-\n  line one\n  line two\n---\n")
            self.assertEqual(common.skill_description(path), "line one line two")


class MemoryDigestTests(unittest.TestCase):
    def test_non_english_titles_keep_ids(self):
        with tempfile.TemporaryDirectory() as root:
            write(os.path.join(root, "memorys", "pitfalls.md"),
                  "## PIT-1: \u4e2d\u6587\u6807\u9898 (2026-01-01)\n## PIT-2: English title\n")
            out = cli.memory_block(root)
            self.assertIn("PIT-1: (non-English title omitted", out)
            self.assertIn("PIT-2: English title", out)


class InheritedInstructionsTests(unittest.TestCase):
    def test_missing_parent_rule_detected(self):
        with tempfile.TemporaryDirectory() as base:
            child = os.path.join(base, "child")
            parent = os.path.join(base, "parent")
            write(os.path.join(child, ".opencode", "opencode.json"),
                  '{"instructions": [".agents/rules/common/testing.md"]}\n')
            source = os.path.join(child, ".agents")
            os.makedirs(source)
            cfg = {"inherit": "child/.agents", "hosts": [{
                "kind": "opencode", "enabled": True, "instructions": ["AGENTS.md"]}]}
            missing = cli.inherited_instructions_missing(source, parent, cfg)
            self.assertEqual(missing, ["../child/.agents/rules/common/testing.md"])
            cfg["hosts"][0]["instructions"].append("../child/.agents/rules/common/testing.md")
            self.assertEqual(cli.inherited_instructions_missing(source, parent, cfg), [])


class MemoryIndexDuplicateTests(unittest.TestCase):
    def _run(self, text):
        old = check_memory_index.MEM
        try:
            with tempfile.TemporaryDirectory() as root:
                check_memory_index.MEM = root
                write(os.path.join(root, "pitfalls.md"), text)
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rc = check_memory_index.main()
                return rc, buf.getvalue()
        finally:
            check_memory_index.MEM = old

    def test_duplicate_id_fails_without_allow(self):
        rc, out = self._run("## PIT-1: a\n## PIT-1: b\n")
        self.assertEqual(rc, 1)
        self.assertIn("duplicate section IDs PIT-1", out)

    def test_declared_duplicate_id_passes(self):
        rc, _ = self._run("<!-- duplicate-id-allow: PIT-1 -->\n## PIT-1: a\n## PIT-1: b\n")
        self.assertEqual(rc, 0)


class SkillLintTests(unittest.TestCase):
    def _run(self, root):
        old = (skill_lint.ROOT, skill_lint.SKILLS, skill_lint.TRIGGERS)
        try:
            skill_lint.ROOT = root
            skill_lint.SKILLS = os.path.join(root, ".agents", "skills")
            skill_lint.TRIGGERS = os.path.join(skill_lint.SKILLS, "TRIGGERS.md")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = skill_lint.main()
            return rc, buf.getvalue()
        finally:
            skill_lint.ROOT, skill_lint.SKILLS, skill_lint.TRIGGERS = old

    def test_owner_row_and_path_required(self):
        with tempfile.TemporaryDirectory() as root:
            skill = os.path.join(root, ".agents", "skills", "alpha")
            write(os.path.join(skill, "SKILL.md"),
                  "---\nname: alpha\ndescription: a\n---\nsee `docs/missing.md`\n")
            write(os.path.join(root, ".agents", "skills", "TRIGGERS.md"),
                  "| Intent | Owning skill |\n|---|---|\n| x | `beta` |\n")
            rc, out = self._run(root)
            self.assertEqual(rc, 1)
            self.assertIn("owns unknown skill: beta", out)
            self.assertIn("no owning row in TRIGGERS.md", out)
            self.assertIn("path docs/missing.md does not resolve", out)

    def test_valid_fixture_passes(self):
        with tempfile.TemporaryDirectory() as root:
            skill = os.path.join(root, ".agents", "skills", "alpha")
            write(os.path.join(skill, "SKILL.md"),
                  "---\nname: alpha\ndescription: a\n---\nsee `docs/ok.md`\n")
            write(os.path.join(root, "docs", "ok.md"), "ok\n")
            write(os.path.join(root, ".agents", "skills", "TRIGGERS.md"),
                  "| Intent | Owning skill |\n|---|---|\n| x | `alpha` |\n")
            rc, _ = self._run(root)
            self.assertEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
