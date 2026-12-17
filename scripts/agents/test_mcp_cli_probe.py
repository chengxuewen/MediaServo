"""mcp_cli generic probe regression tests: pixi-env PATH execution + missing."""
import importlib.util
import os
import stat
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mcp_cli", os.path.join(HERE, "mcp_cli.py"))
mcp_cli = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mcp_cli)


class McpCliProbeTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name
        self._old_root = mcp_cli.ROOT
        mcp_cli.ROOT = self.root
        env_bin = os.path.join(self.root, ".pixi", "envs", "fake", "bin")
        os.makedirs(env_bin)
        self.probe_bin = os.path.join(env_bin, "fake-probe")
        with open(self.probe_bin, "w", encoding="utf-8") as handle:
            handle.write("#!/bin/sh\necho 'fake-probe 9.9.9'\n")
        os.chmod(self.probe_bin, stat.S_IRWXU)

    def tearDown(self):
        mcp_cli.ROOT = self._old_root
        self._tmp.cleanup()

    def test_probe_runs_in_pixi_env_path(self):
        version, status = mcp_cli.run_probe({
            "kind": "pixi",
            "pixi_env": "fake",
            "probe": ["fake-probe", "--version"],
        })
        self.assertIsNone(status)
        self.assertEqual(version, "fake-probe 9.9.9")

    def test_missing_probe_field_is_missing(self):
        version, status = mcp_cli.run_probe({"kind": "pixi", "pixi_env": "fake"})
        self.assertIsNone(version)
        self.assertEqual(status, "missing")

    def test_missing_probe_binary_is_missing(self):
        version, status = mcp_cli.run_probe({
            "kind": "pixi",
            "pixi_env": "fake",
            "probe": ["no-such-probe-binary"],
        })
        self.assertIsNone(version)
        self.assertEqual(status, "missing")

    def test_probe_nonzero_is_error(self):
        version, status = mcp_cli.run_probe({
            "kind": "pixi",
            "pixi_env": "fake",
            "probe": [sys.executable, "-c", "import sys; sys.exit(3)"],
        })
        self.assertIsNone(version)
        self.assertEqual(status, "error")


if __name__ == "__main__":
    unittest.main()
