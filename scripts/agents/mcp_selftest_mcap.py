#!/usr/bin/env python3
"""End-to-end acceptance for the local-mcap MCP leg (quick, deterministic).

Covers the fixture hashes, MCP agent face (JSON-RPC handshake, tools/list,
tools/call), read/write/verify contracts, boundary negatives, damaged-fixture
error-code mapping, concurrent publish, non-owner rules, debug CLI entry
points, registry/probe wiring, host MCP surfaces and an optional real run/diag
sample. The 256 MiB performance measurement lives in mcp_perf_mcap.py.

Usage: pixi run -e mcap mcp-selftest-mcap
Exit: 0 when every item passes; 1 otherwise.
"""

import importlib
import os
import shutil
import sys
import tempfile
from importlib.metadata import version
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import lz4  # noqa: E402
import mcap  # noqa: E402
import zstandard  # noqa: E402

from mcp_selftest_mcap_live import check_live  # noqa: E402
from mcp_selftest_mcap_read import (  # noqa: E402
    check_read_boundaries,
    check_read_face,
)
from mcp_selftest_mcap_support import (  # noqa: E402
    FIXTURES,
    TMP_BASE,
    Context,
    McpClient,
    check,
    derive_fixtures,
    load_module,
    results,
    verify_fixture_hashes,
)
from mcp_selftest_mcap_system import (  # noqa: E402
    check_debug_and_registry,
    check_owner_and_concurrency,
)
from mcp_selftest_mcap_write import (  # noqa: E402
    check_verify,
    check_write_positive,
    check_write_roots_configs,
)


def run_version_checks():
    ok_hashes, _verified, hash_detail = verify_fixture_hashes()
    check("0 fixture sha256 hashes", ok_hashes, hash_detail)
    if not ok_hashes:
        return False
    check("0 fixture provenance", (FIXTURES / "PROVENANCE.md").is_file(), "missing")
    check("0 mcap version 1.7.0", version("mcap") == "1.7.0", version("mcap"))
    check("0 mcp version 2.3.0", version("mcp") == "2.3.0", version("mcp"))
    check("0 lz4 pinned import", bool(lz4) and version("lz4") == "4.4.5", version("lz4"))
    check(
        "0 zstandard pinned import",
        bool(zstandard) and version("zstandard") == "0.26.0",
        version("zstandard"),
    )
    check("0 mcap module import", hasattr(mcap, "__version__"), "missing __version__")
    return True


def main():
    print("== local-mcap MCP acceptance ==")
    if not run_version_checks():
        print("\n== 0/%d passed ==" % len(results))
        return 1
    mod = load_module()
    store_mod = importlib.import_module("mcp_mcap_store")

    tmp = Path(tempfile.mkdtemp(
        prefix="mcap-selftest-", dir=str(TMP_BASE) if TMP_BASE else None
    ))
    read_root = tmp / "read"
    write_root = tmp / "write"
    outside = tmp / "outside"
    read_root.mkdir()
    write_root.mkdir()
    outside.mkdir()
    derive_fixtures(read_root, outside, tmp)
    ctx = Context(tmp, read_root, write_root, outside)
    ctx.mod = mod
    ctx.store_mod = store_mod
    os.environ["MEDIASERVO_MCAP_ROOTS"] = ctx.read_env
    os.environ["MEDIASERVO_MCAP_WRITE_ROOTS"] = str(write_root)
    ctx.client = McpClient(ctx.main_env)
    try:
        check("1 server info local-mcap", ctx.client.server_info.get("name") == "local-mcap",
              ctx.client.server_info)
        check_read_face(ctx)
        check_live(ctx)
        check_write_positive(ctx)
        check_verify(ctx)
        check_read_boundaries(ctx)
        check_write_roots_configs(ctx)
        check_owner_and_concurrency(ctx)
        check_debug_and_registry(ctx)
    finally:
        stderr_all = ctx.client.close()
        for extra in ctx.extra_clients:
            stderr_all += extra.close()
        check("1 no Python traceback in server stderr", "Traceback" not in stderr_all,
              stderr_all[-500:])
        shutil.rmtree(tmp, ignore_errors=True)

    failed = [item for item in results if not item[1]]
    print("\n== %d/%d passed ==" % (len(results) - len(failed), len(results)))
    if failed:
        for name, _ok, detail in failed:
            print(f"FAILED: {name} :: {str(detail)[:300]}")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
