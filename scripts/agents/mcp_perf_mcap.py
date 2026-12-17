#!/usr/bin/env python3
"""256 MiB streaming verify measurement for local-mcap (evidence / --full gate).

Generates a disposable ~256 MiB uncompressed MCAP slice, runs verify_slice in a
fresh process, records peak RSS and elapsed time to out/mcap-perf.json, and
checks the calibrated bounds. Not part of the quick all-gates lane.

Usage: pixi run -e mcap mcp-perf-mcap
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from mcap.writer import CompressionType, IndexType, Writer

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MODULE_PATH = HERE / "mcp-mcap.py"
TARGET_BYTES = 256 * 1024 * 1024
PAYLOAD_SIZE = 64 * 1024
MESSAGE_COUNT = 4200  # 4200 * 64 KiB ≈ 275 MiB raw payload
MAX_PEAK_RSS_MIB = 128.0
MAX_ELAPSED_SECONDS = 10.0
EVIDENCE_PATH = ROOT / "out" / "mcap-perf.json"


def build_large_slice(path: Path) -> int:
    with open(path, "wb") as handle:
        writer = Writer(
            handle,
            chunk_size=262144,
            compression=CompressionType.NONE,
            index_types=IndexType.ALL,
        )
        writer.start()
        channel_id = writer.register_channel("/perf/synthetic", "application/json", 0)
        blob = json.dumps({"pad": "x" * PAYLOAD_SIZE}).encode("utf-8")
        for index in range(MESSAGE_COUNT):
            writer.add_message(channel_id, 1000 + index, blob, 1000 + index, index % 65536)
        writer.finish()
    return path.stat().st_size


MEASURE_CODE = (
    "import importlib.util, json, resource, time, sys\n"
    "spec = importlib.util.spec_from_file_location('mcp_mcap', sys.argv[1])\n"
    "mod = importlib.util.module_from_spec(spec); spec.loader.exec_module(mod)\n"
    "t0 = time.perf_counter()\n"
    "result = mod.verify_slice_data(sys.argv[2])\n"
    "elapsed = time.perf_counter() - t0\n"
    "rss_kib = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss\n"
    "print(json.dumps({'ok': result['ok'], 'message_count': result['message_count'],"
    " 'error_count': len(result['errors']), 'elapsed_seconds': elapsed,"
    " 'peak_rss_mib': rss_kib / 1024.0}))\n"
)


def _measure_slice(slice_path: Path, tmp: Path):
    env = dict(os.environ)
    env["MEDIASERVO_MCAP_ROOTS"] = str(tmp)
    proc = subprocess.run(
        [sys.executable, "-c", MEASURE_CODE, str(MODULE_PATH), str(slice_path)],
        cwd=str(ROOT), capture_output=True, text=True, env=env, timeout=600,
    )
    if proc.returncode != 0:
        print(proc.stdout, proc.stderr, file=sys.stderr)
        return None
    return json.loads(proc.stdout.strip().splitlines()[-1])


def _check_bounds(metrics: dict) -> bool:
    if not metrics.get("ok") or metrics.get("error_count", 1) != 0:
        print("[mcap-perf] ERROR: verify failed", file=sys.stderr)
        return False
    if metrics["peak_rss_mib"] >= MAX_PEAK_RSS_MIB:
        print(f"[mcap-perf] ERROR: RSS over {MAX_PEAK_RSS_MIB} MiB", file=sys.stderr)
        return False
    if metrics["elapsed_seconds"] >= MAX_ELAPSED_SECONDS:
        print(f"[mcap-perf] ERROR: elapsed over {MAX_ELAPSED_SECONDS}s", file=sys.stderr)
        return False
    return True


def main() -> int:
    tmp = Path(tempfile.mkdtemp(
        prefix="mcap-perf-",
        dir="/tmp/opencode" if Path("/tmp/opencode").is_dir() else None,
    ))
    try:
        slice_path = tmp / "large.mcap"
        print(f"[mcap-perf] generating ~256 MiB slice ({MESSAGE_COUNT} messages) ...")
        started = time.time()
        size_bytes = build_large_slice(slice_path)
        print(f"[mcap-perf] slice ready: {size_bytes} bytes in {time.time() - started:.1f}s")
        if size_bytes < TARGET_BYTES:
            print(f"[mcap-perf] ERROR: slice {size_bytes} < target {TARGET_BYTES}", file=sys.stderr)
            return 1
        metrics = _measure_slice(slice_path, tmp)
        if metrics is None:
            return 1
        metrics.update({
            "slice_bytes": size_bytes,
            "payload_size_bytes": PAYLOAD_SIZE,
            "target_rss_mib": MAX_PEAK_RSS_MIB,
            "target_elapsed_seconds": MAX_ELAPSED_SECONDS,
        })
        EVIDENCE_PATH.parent.mkdir(parents=True, exist_ok=True)
        EVIDENCE_PATH.write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
        print(
            f"[mcap-perf] verify ok={metrics['ok']} messages={metrics['message_count']} "
            f"elapsed={metrics['elapsed_seconds']:.2f}s "
            f"peak_rss={metrics['peak_rss_mib']:.1f}MiB -> {EVIDENCE_PATH}"
        )
        return 0 if _check_bounds(metrics) else 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
