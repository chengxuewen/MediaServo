"""Owner / concurrency / CLI / registry selftest cases for local-mcap."""

import concurrent.futures
import importlib.util
import json
import os
import subprocess
import sys
import threading
import unittest.mock
from pathlib import Path

from mcp_selftest_mcap_support import (
    FIXTURES,
    HERE,
    MODULE_PATH,
    ROOT,
    SPARSE_CHANNELS,
    SPARSE_MESSAGES,
    check,
    check_host_surfaces,
)



def check_owner_and_concurrency(ctx):
    check_owner_cleanup(ctx)
    check_concurrency(ctx)


def check_owner_cleanup(ctx):
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    client = ctx.client
    read_root = ctx.read_root
    write_root = ctx.write_root
    mod = ctx.mod
    store_mod = ctx.store_mod
    real_uid = os.geteuid()
    with unittest.mock.patch.object(os, "geteuid", return_value=real_uid + 1):
        read_allowed = mod.describe_slice_data(str(read_root / "data-2ch.mcap"))
        read_verify = mod.verify_slice_data(str(read_root / "data-2ch.mcap"))
        write_denied = None
        try:
            mod.write_slice_data(
                str(write_root / "non-owner.mcap"), sparse_channels, sparse_messages
            )
        except mod.ToolError as exc:
            write_denied = json.loads(str(exc))["error"]["code"]
    check(
        "8 non-owner read allowed / write rejected",
        read_allowed.get("message_count") == 116
        and read_verify.get("ok") is True
        and write_denied == "access_denied"
        and not (write_root / "non-owner.mcap").exists(),
        f"read={read_allowed.get('message_count')} write={write_denied}",
    )
    retry_path = write_root / "retry-after-failure.mcap"
    with unittest.mock.patch.object(
        store_mod, "Writer", side_effect=RuntimeError("injected failure")
    ):
        failed_code = None
        try:
            mod.write_slice_data(str(retry_path), sparse_channels, sparse_messages)
        except mod.ToolError as exc:
            failed_code = json.loads(str(exc))["error"]["code"]
    leftover_tmp = Path(str(retry_path) + ".tmp").exists()
    absent_after_failure = not retry_path.exists()
    retry_write = client.tool_json("write_slice", {
        "path": str(retry_path),
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 write failure cleanup + retry succeeds",
        failed_code == "write_failed"
        and absent_after_failure
        and not leftover_tmp
        and retry_write.get("message_count") == 2
        and retry_path.exists()
        and not Path(str(retry_path) + ".tmp").exists(),
        f"code={failed_code} leftover={leftover_tmp} absent={absent_after_failure} "
        f"retry={retry_write}",
    )


def check_concurrency(ctx):
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    write_root = ctx.write_root
    mod = ctx.mod
    def attempt_write(path_str, barrier):
        barrier.wait(timeout=10)
        try:
            mod.write_slice_data(path_str, sparse_channels, sparse_messages)
            return "ok"
        except mod.ToolError as exc:
            return json.loads(str(exc))["error"]["code"]

    concurrent_same = write_root / "same-name.mcap"
    barrier = threading.Barrier(4)
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        outcomes = list(pool.map(lambda _: attempt_write(str(concurrent_same), barrier), range(4)))
    same_verify = mod.verify_slice_data(str(concurrent_same))
    check(
        "9 concurrent same-name exactly one success",
        outcomes.count("ok") == 1
        and outcomes.count("already_exists") == 3
        and same_verify.get("ok") is True
        and not Path(str(concurrent_same) + ".tmp").exists(),
        outcomes,
    )
    barrier = threading.Barrier(4)
    distinct_paths = [write_root / f"parallel-{index}.mcap" for index in range(4)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        outcomes = list(pool.map(
            lambda path_obj: attempt_write(str(path_obj), barrier), distinct_paths
        ))
    check(
        "9 concurrent distinct names all succeed",
        outcomes == ["ok"] * 4
        and all(mod.verify_slice_data(str(path_obj)).get("ok") is True
                for path_obj in distinct_paths),
        outcomes,
    )


def check_debug_and_registry(ctx):
    check_debug_cli(ctx)
    check_real_and_registry(ctx)


def check_debug_cli(ctx):
    write_root = ctx.write_root
    read_env = ctx.read_env
    debug_env = dict(os.environ)
    debug_env["MEDIASERVO_MCAP_ROOTS"] = read_env
    debug_env["MEDIASERVO_MCAP_WRITE_ROOTS"] = str(write_root)
    probe_proc = subprocess.run(
        [sys.executable, str(MODULE_PATH), "--probe"],
        cwd=str(ROOT), capture_output=True, text=True, env=debug_env, timeout=30,
    )
    check(
        "10 debug --probe",
        probe_proc.returncode == 0
        and probe_proc.stdout.startswith("local-mcap 2.3.0")
        and "read_roots" in probe_proc.stdout,
        probe_proc.stdout[:200] + probe_proc.stderr[:200],
    )
    denied_proc = subprocess.run(
        [sys.executable, str(MODULE_PATH), "--read", "/etc/passwd"],
        cwd=str(ROOT), capture_output=True, text=True, env=debug_env, timeout=30,
    )
    check(
        "10 debug --read denied",
        denied_proc.returncode != 0
        and "access_denied" in denied_proc.stdout
        and "Traceback" not in (denied_proc.stdout + denied_proc.stderr),
        denied_proc.stdout[:200] + denied_proc.stderr[:200],
    )
    debug_sandbox = write_root / "debug.mcap"
    write_proc = subprocess.run(
        [sys.executable, str(MODULE_PATH), "--write-slice", str(debug_sandbox),
         "--fixture", str(FIXTURES / "fixture.json")],
        cwd=str(ROOT), capture_output=True, text=True, env=debug_env, timeout=30,
    )
    verify_proc = subprocess.run(
        [sys.executable, str(MODULE_PATH), "--verify", str(debug_sandbox)],
        cwd=str(ROOT), capture_output=True, text=True, env=debug_env, timeout=30,
    )
    check(
        "10 debug --write-slice/--verify",
        write_proc.returncode == 0 and verify_proc.returncode == 0
        and json.loads(write_proc.stdout).get("message_count") == 2
        and json.loads(verify_proc.stdout).get("ok") is True,
        write_proc.stdout[:200] + verify_proc.stdout[:200] + write_proc.stderr[:200],
    )


def check_real_and_registry(ctx):
    check_real_sample(ctx)
    check_registry_and_gates(ctx)


def check_real_sample(ctx):
    client = ctx.client
    real_root = ROOT / "run" / "diag"
    real_slices = sorted(real_root.glob("*.mcap")) if real_root.is_dir() else []
    if not real_slices:
        print("SKIP: no run/diag sample")
    else:
        sample_path = str(real_slices[0])
        sample_desc = client.tool_json("describe_slice", {"path": sample_path})
        sample_read = client.tool_text("read_messages", {
            "path": sample_path, "limit": 1,
        }).splitlines()
        sample_verify = client.tool_json("verify_slice", {"path": sample_path})
        check(
            "11 real run/diag sample e2e",
            isinstance(sample_desc.get("channels"), list)
            and len(sample_desc.get("channels", [])) > 0
            and len(sample_read) <= 1
            and sample_verify.get("ok") is True,
            sample_verify,
        )


def check_registry_and_gates(ctx):
    # --- registry, probe, gates, host surfaces ---
    registry = json.loads(
        (HERE / "mcp-servers.json").read_text(encoding="utf-8")
    )
    entry = registry.get("local-mcap", {})
    check(
        "12 registry local-mcap complete",
        entry.get("kind") == "pixi"
        and entry.get("pixi_env") == "mcap"
        and entry.get("task") == "mcp-mcap"
        and entry.get("version") == "2.3.0"
        and isinstance(entry.get("probe"), list)
        and entry["probe"][:2] == ["python3", "scripts/agents/mcp-mcap.py"],
        entry,
    )
    cli_spec = importlib.util.spec_from_file_location(
        "mcp_cli_selftest", str(HERE / "mcp_cli.py")
    )
    cli_mod = importlib.util.module_from_spec(cli_spec)
    cli_spec.loader.exec_module(cli_mod)
    probed_version, probed_status = cli_mod.run_probe(entry)
    no_probe_version, no_probe_status = cli_mod.run_probe({"kind": "pixi", "pixi_env": "mcap"})
    missing_probe_version, missing_probe_status = cli_mod.run_probe({
        "kind": "pixi", "pixi_env": "mcap", "probe": ["no-such-mcap-probe-binary"],
    })
    check(
        "12 mcp_cli probe generic/missing",
        probed_status is None and "2.3.0" in (probed_version or "")
        and no_probe_status == "missing" and no_probe_version is None
        and missing_probe_status == "missing" and missing_probe_version is None,
        (probed_version, probed_status, no_probe_status, missing_probe_status),
    )
    status_proc = subprocess.run(
        [sys.executable, str(HERE / "mcp_cli.py"), "status"],
        cwd=str(ROOT), capture_output=True, text=True, timeout=60,
    )
    check(
        "12 mcp status shows local-mcap version",
        status_proc.returncode == 0
        and "local-mcap" in status_proc.stdout
        and "local-mcap 2.3.0" in status_proc.stdout,
        status_proc.stdout[-400:] + status_proc.stderr[-200:],
    )
    gate_proc = subprocess.run(
        [sys.executable, str(HERE / "gate_mcp.py")],
        cwd=str(ROOT), capture_output=True, text=True, timeout=30,
    )
    check("12 gate_mcp rc=0", gate_proc.returncode == 0,
          gate_proc.stdout[-300:] + gate_proc.stderr[-200:])
    gates_text = (ROOT / "scripts" / "all-gates.sh").read_text(encoding="utf-8")
    check(
        "12 all-gates wiring quick/perf",
        "mcp-selftest-mcap" in gates_text
        and "mcp-perf-mcap" in gates_text
        and "e2e-foxglove-live-mcp.sh" in gates_text,
        "missing gate wiring",
    )
    surfaces_ok, surfaces_detail = check_host_surfaces(ROOT, "submodule")
    check("12 submodule MCP host surfaces", surfaces_ok, surfaces_detail)
    parent_workspace = ROOT.parent.parent
    if (parent_workspace / ".agents" / "targets.json").is_file():
        parent_ok, parent_detail = check_host_surfaces(parent_workspace, "workspace")
        check("12 workspace MCP host surfaces", parent_ok, parent_detail)
    else:
        print("SKIP: no workspace targets.json")
