"""Tests for the agent role renderer (agent-subagent-layer B2, plan 3.4).

Pure parse/render over temporary fixtures -- no real .agents/agents needed.
"""
import os
import tempfile
import unittest

import cli

CANON = """---
name: reviewer
description: Read-only code review. Use after writing code.
mode: subagent
read_only: true
tools: [read, grep, glob]
skills: [browser-testing]
model: inherit
---
You are a reviewer.
"""

WRITABLE = """---
name: rust-core
description: Rust implementation.
read_only: false
tools: [read, grep, glob, shell, write, edit]
---
You implement Rust.
"""


def parse(text):
    with tempfile.TemporaryDirectory() as root:
        path = os.path.join(root, "role.md")
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)
        return cli.parse_agent(path)


class ParseTests(unittest.TestCase):
    def test_parse_fields(self):
        agent = parse(CANON)
        self.assertEqual(agent["name"], "reviewer")
        self.assertEqual(agent["mode"], "subagent")
        self.assertTrue(agent["read_only"])
        self.assertEqual(agent["tools"], ["read", "grep", "glob"])
        self.assertEqual(agent["skills"], ["browser-testing"])
        self.assertEqual(agent["model"], "inherit")
        self.assertIn("You are a reviewer.", agent["body"])

    def test_parse_defaults(self):
        agent = parse("---\nname: x\ndescription: d\n---\nbody\n")
        self.assertEqual(agent["mode"], "subagent")
        self.assertFalse(agent["read_only"])
        self.assertEqual(agent["tools"], [])


class RenderTests(unittest.TestCase):
    def test_codebuddy_readonly_strips_write(self):
        agent = parse(CANON)
        out = cli.render_agent("codebuddy", agent)
        self.assertIn("name: reviewer", out)
        self.assertIn("tools: Read, Grep, Glob", out)
        self.assertNotIn("Write", out)
        self.assertIn("skills: browser-testing", out)
        self.assertIn("model: inherit", out)

    def test_codebuddy_writable_keeps_write(self):
        agent = parse(WRITABLE)
        out = cli.render_agent("codebuddy", agent)
        self.assertIn("Write", out)
        self.assertIn("Edit", out)
        self.assertIn("Bash", out)

    def test_qoder_readonly_emits_tools(self):
        agent = parse(CANON)
        out = cli.render_agent("qoder", agent)
        self.assertIn("tools: Read, Grep, Glob", out)
        self.assertNotIn("SearchReplace", out)

    def test_qoder_writable_omits_tools(self):
        # O-32 two-state: a tools field would force read-only, so writable
        # Qoder roles must NOT carry one.
        agent = parse(WRITABLE)
        out = cli.render_agent("qoder", agent)
        self.assertNotIn("tools:", out)
        self.assertIn("name: rust-core", out)

    def test_opencode_v1_readonly_boolean_deny(self):
        agent = parse(CANON)
        out = cli.render_agent("opencode", agent, dialect="v1")
        self.assertIn("write: false", out)
        self.assertIn("edit: false", out)
        self.assertIn("bash: false", out)
        self.assertIn("mode: subagent", out)
        self.assertNotIn("name:", out)  # id = file name

    def test_opencode_writable_enables_tools(self):
        agent = parse(WRITABLE)
        out = cli.render_agent("opencode", agent, dialect="v1")
        self.assertIn("write: true", out)
        self.assertIn("bash: true", out)

    # ---- v2 dialect (B2; review-convergence follow-through) ----------------
    def test_opencode_v2_readonly_uses_permissions(self):
        agent = parse(CANON)
        out = cli.render_agent("opencode", agent, dialect="v2")
        self.assertIn("permissions:", out)
        self.assertIn('action: "edit"', out)
        self.assertIn('action: "shell"', out)
        self.assertIn("effect: deny", out)
        # the v1 boolean map must never appear next to v2 rules
        self.assertNotIn("tools:", out)
        self.assertNotIn("write: false", out)

    def test_opencode_v2_writable_stays_allow_all(self):
        agent = parse(WRITABLE)
        out = cli.render_agent("opencode", agent, dialect="v2")
        self.assertIn("permissions:", out)
        self.assertIn('action: "*"', out)
        self.assertIn("effect: allow", out)
        # invariant 2: writable roles must not be tightened versus v1
        self.assertNotIn("effect: deny", out)
        self.assertNotIn("tools:", out)

    def test_opencode_v2_never_mixes_v1_fields(self):
        # official rule: a file carrying `permissions` is read whole as v2 and
        # any v1 field is ignored with a warning -> never emit both shapes.
        for src in (CANON, WRITABLE):
            out = cli.render_agent("opencode", parse(src), dialect="v2")
            self.assertNotIn("tools:", out)
            self.assertNotIn("name:", out)

    def test_opencode_mcp_v2_nests_under_servers(self):
        servers = {
            "on": {"type": "stdio", "command": "bash", "args": ["x"]},
            "off": {"type": "stdio", "command": "bash", "args": ["y"], "enabled": False},
            "remote": {"type": "remote", "url": "https://e/x", "enabled": False},
        }
        out = cli.opencode_mcp(servers, "L", dialect="v2")
        self.assertFalse(out["on"]["disabled"])
        self.assertTrue(out["off"]["disabled"])
        self.assertTrue(out["remote"]["disabled"])
        self.assertNotIn("enabled", out["on"])

    def test_opencode_mcp_v2_carries_protocol_pin(self):
        servers = {"pinned": {"type": "stdio", "command": "bash", "args": ["x"],
                              "protocol": "2026-07-28"}}
        out = cli.opencode_mcp(servers, "L", dialect="v2")
        self.assertEqual(out["pinned"]["protocol"], "2026-07-28")
        self.assertNotIn("protocol", cli.host_mcp(servers, "L")["pinned"])

    def test_opencode_mcp_v1_unchanged(self):
        servers = {"on": {"type": "stdio", "command": "bash", "args": ["x"]}}
        out = cli.opencode_mcp(servers, "L", dialect="v1")
        self.assertTrue(out["on"]["enabled"])
        self.assertNotIn("disabled", out["on"])

    def test_render_keeps_body(self):
        agent = parse(CANON)
        for kind in ("codebuddy", "qoder", "opencode"):
            self.assertIn("You are a reviewer.", cli.render_agent(kind, agent))


if __name__ == "__main__":
    unittest.main()