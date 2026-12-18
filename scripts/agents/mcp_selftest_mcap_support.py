"""Shared helpers for the local-mcap selftest cases."""

import hashlib
import importlib.util
import json
import os
import select
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path

from mcap.writer import CompressionType, IndexType, Writer

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MODULE_PATH = HERE / "mcp-mcap.py"
FIXTURES = ROOT / "scripts" / "fixtures" / "mcap"
TMP_BASE = Path("/tmp/opencode") if Path("/tmp/opencode").is_dir() else None

SPARSE_CHANNELS = [
    {"id": 7, "topic": "/written/a", "message_encoding": "json"},
    {"id": 9, "topic": "/written/b", "message_encoding": "json"},
]
SPARSE_MESSAGES = [
    {"channel_id": 7, "log_time_ns": 1000, "sequence": 1,
     "payload": {"value": 1, "label": "first"}},
    {"channel_id": 9, "log_time_ns": 2500, "publish_time_ns": 2600,
     "payload": {"value": 2}},
]

results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok), detail))
    print(("PASS  " if ok else "FAIL  ") + name + (
        ("  -- " + str(detail)) if detail and not ok else ""
    ))


def load_module():
    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    spec = importlib.util.spec_from_file_location("mcp_mcap", str(MODULE_PATH))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def walk_records(data):
    pos = 8
    while pos + 9 <= len(data):
        opcode = data[pos]
        length = struct.unpack_from("<Q", data, pos + 1)[0]
        body_start = pos + 9
        yield opcode, pos, body_start, length
        if opcode == 0x02:
            break
        pos = body_start + length


def make_mcap(path, channels, messages, compression=CompressionType.LZ4, **kwargs):
    with open(path, "wb") as handle:
        writer = Writer(handle, compression=compression, **kwargs)
        writer.start()
        ids = {}
        for topic, encoding in channels:
            ids[topic] = writer.register_channel(topic, encoding, 0)
        for topic, log_time, payload in messages:
            writer.add_message(ids[topic], log_time, payload, log_time, 0)
        writer.finish()


def make_schema_mcap(path, topic, schema_name, schema_encoding, payload):
    with open(path, "wb") as handle:
        writer = Writer(handle, compression=CompressionType.LZ4)
        writer.start()
        schema_id = writer.register_schema(schema_name, schema_encoding, b"{}")
        channel_id = writer.register_channel(topic, "json", schema_id)
        writer.add_message(channel_id, 100, payload, 100, 0)
        writer.finish()


class McpClient:
    def __init__(self, env):
        self.proc = subprocess.Popen(
            [sys.executable, str(MODULE_PATH)],
            cwd=str(ROOT),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
            env=env,
        )
        self.next_id = 0
        init = self.request("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "mcp-selftest-mcap", "version": "1"},
        })
        self.server_info = (init.get("result") or {}).get("serverInfo") or {}
        self.notify("notifications/initialized", {})

    def _send(self, payload):
        self.proc.stdin.write(json.dumps(payload) + "\n")
        self.proc.stdin.flush()

    def notify(self, method, params):
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method, params=None):
        self.next_id += 1
        request_id = self.next_id
        self._send({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": method,
            "params": params or {},
        })
        deadline = time.time() + 20
        while time.time() < deadline:
            ready, _, _ = select.select([self.proc.stdout], [], [], max(0, deadline - time.time()))
            if not ready:
                break
            line = self.proc.stdout.readline()
            if not line:
                break
            line = line.strip()
            if not line:
                continue
            message = json.loads(line)
            if message.get("id") == request_id:
                return message
        raise RuntimeError(f"no JSON-RPC response for {method}")

    def call_tool(self, name, arguments=None):
        return self.request("tools/call", {"name": name, "arguments": arguments or {}})

    def tool_result_text(self, response):
        result = response.get("result") or {}
        content = result.get("content") or []
        return content[0].get("text", "") if content else ""

    def tool_error_code(self, response):
        result = response.get("result") or {}
        if not result.get("isError"):
            return None
        try:
            payload = json.loads(self.tool_result_text(response))
        except ValueError:
            return None
        return (payload.get("error") or {}).get("code")

    def tool_json(self, name, arguments=None):
        response = self.call_tool(name, arguments)
        result = response.get("result") or {}
        if result.get("isError"):
            raise AssertionError(f"tool {name} failed: {self.tool_result_text(response)}")
        return json.loads(self.tool_result_text(response))

    def tool_text(self, name, arguments=None):
        response = self.call_tool(name, arguments)
        result = response.get("result") or {}
        if result.get("isError"):
            raise AssertionError(f"tool {name} failed: {self.tool_result_text(response)}")
        return self.tool_result_text(response)

    def close(self):
        self.proc.terminate()
        try:
            _, stderr = self.proc.communicate(timeout=10)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            _, stderr = self.proc.communicate()
        return stderr or ""


class Context:
    def __init__(self, tmp, read_root, write_root, outside):
        self.tmp = tmp
        self.read_root = read_root
        self.write_root = write_root
        self.outside = outside
        self.fixtures = FIXTURES
        self.read_env = os.pathsep.join([str(FIXTURES), str(read_root)])
        self.main_env = dict(os.environ)
        self.main_env["MEDIASERVO_MCAP_ROOTS"] = self.read_env
        self.main_env["MEDIASERVO_MCAP_WRITE_ROOTS"] = str(write_root)
        self.extra_clients = []
        self.client = None


def verify_fixture_hashes():
    sums_path = FIXTURES / "SHA256SUMS"
    provenance = FIXTURES / "PROVENANCE.md"
    if not sums_path.is_file() or not provenance.is_file():
        return False, 0, "missing SHA256SUMS or PROVENANCE.md"
    verified = 0
    for line in sums_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            continue
        digest, name = line.split(None, 1)
        path = FIXTURES / name.strip()
        if not path.is_file():
            return False, verified, f"missing fixture {name}"
        actual = hashlib.sha256(path.read_bytes()).hexdigest()
        if actual != digest:
            return False, verified, f"hash mismatch {name}: {actual}"
        verified += 1
    return verified >= 4, verified, f"verified {verified} files"


def derive_fixtures(read_root, outside, tmp):
    data = (FIXTURES / "data-2ch.mcap").read_bytes()
    _derive_damaged(read_root, outside, tmp, data)
    _derive_synthetic(read_root)
    _derive_special(read_root, outside, data)


def _derive_damaged(read_root, outside, tmp, data):
    (read_root / "data-2ch.mcap").write_bytes(data)
    shutil.copyfile(FIXTURES / "log-5ch-zero.mcap", read_root / "log-5ch-zero.mcap")
    shutil.copyfile(FIXTURES / "recovered.mcap", read_root / "recovered.mcap")
    shutil.copyfile(FIXTURES / "data-2ch.mcap", outside / "evil.mcap")
    evil_dir = tmp / "read-evil"
    evil_dir.mkdir()
    (evil_dir / "evil.mcap").write_bytes(data)
    (read_root / "truncated.mcap").write_bytes(data[: len(data) // 2])
    (read_root / "missing-footer.mcap").write_bytes(data[:-37])
    (read_root / "bad-magic.mcap").write_bytes(b"NOTMCAP!" + data[8:])
    mutated = bytearray(data)
    for opcode, _pos, body_start, _length in walk_records(data):
        if opcode == 0x06:
            struct.pack_into("<I", mutated, body_start + 24, 0xDEADBEEF)
            break
    (read_root / "crc-bad.mcap").write_bytes(bytes(mutated))
    mutated = bytearray(data)
    for opcode, pos, _body_start, _length in walk_records(data):
        if opcode == 0x06:
            struct.pack_into("<Q", mutated, pos + 1, 0x7FFFFFFF)
            break
    (read_root / "record-too-large.mcap").write_bytes(bytes(mutated))
    for opcode, _pos, body_start, _length in walk_records(data):
        if opcode == 0x06:
            comp_len = struct.unpack_from("<I", data, body_start + 28)[0]
            mutated = bytearray(data)
            mutated[body_start + 32 : body_start + 32 + comp_len] = b"zzz"[:comp_len]
            (read_root / "unknown-compression.mcap").write_bytes(bytes(mutated))
            break


def _derive_synthetic(read_root):
    make_mcap(
        read_root / "no-summary.mcap",
        [("/no-summary", "json")],
        [("/no-summary", 100, b'{"no_summary":true}')],
        repeat_channels=False,
        repeat_schemas=False,
        use_statistics=False,
        use_summary_offsets=False,
        index_types=IndexType.NONE,
    )
    make_mcap(
        read_root / "bad-json.mcap",
        [("/bad-json", "json")],
        [("/bad-json", 100, b"not json")],
    )
    make_mcap(
        read_root / "bad-utf8.mcap",
        [("/bad-utf8", "json")],
        [("/bad-utf8", 100, b"\xff\xfe")],
    )
    make_mcap(
        read_root / "non-json-enc.mcap",
        [("/non-json", "application/x-custom")],
        [("/non-json", 100, b"\x00\xff")],
    )
    make_schema_mcap(
        read_root / "log-schema-name-bad.mcap",
        "/diag/log",
        "other.Log",
        "jsonschema",
        b'{"message":"wrong schema name"}',
    )
    make_schema_mcap(
        read_root / "log-schema-encoding-bad.mcap",
        "/diag/log",
        "foxglove.Log",
        "protobuf",
        b'{"message":"wrong schema encoding"}',
    )
    make_schema_mcap(
        read_root / "log-schema-ok.mcap",
        "/diag/log",
        "foxglove.Log",
        "jsonschema",
        b'{"message":"valid schema"}',
    )
    many_messages = [
        ("/synthetic/a", 1000 + index * 10, json.dumps({"i": index}).encode())
        for index in range(250)
    ]
    make_mcap(
        read_root / "many-250.mcap",
        [("/synthetic/a", "json")],
        many_messages,
        chunk_size=4096,
    )
    medium_messages = [
        ("/medium/a", 10_000 + index, json.dumps({"i": index, "pad": "x" * 200}).encode())
        for index in range(1000)
    ]
    make_mcap(
        read_root / "medium.mcap",
        [("/medium/a", "json")],
        medium_messages,
        chunk_size=8192,
    )


def _derive_special(read_root, outside, data):
    (read_root / "x.mcap.tmp").write_bytes(data)
    (read_root / "x.mcap.lock").write_bytes(data)
    (read_root / "y.mcap.recovering.tmp").write_bytes(data)
    quarantine = read_root / "quarantine"
    quarantine.mkdir()
    (quarantine / "evil.mcap").write_bytes(data)
    (read_root / "symlink-out.mcap").symlink_to(outside / "evil.mcap")
    (read_root / "symlink-in.mcap").symlink_to(read_root / "data-2ch.mcap")
    (read_root / "parent-link").symlink_to(read_root)
    (read_root / "parent-out-link").symlink_to(outside)

def check_host_surfaces(workspace_root, label):
    targets_path = workspace_root / ".agents" / "targets.json"
    if not targets_path.is_file():
        return True, f"{label}: no targets.json"
    targets = json.loads(targets_path.read_text(encoding="utf-8"))
    dialect = targets.get("opencode_dialect", "v1")
    failures = []
    checked = []
    for host in targets.get("hosts", []):
        if "mcp" not in host.get("surfaces", []):
            continue
        file_rel = host.get("file")
        if not file_rel:
            failures.append(f"{label}:{host.get('label')} has no file")
            continue
        path = workspace_root / file_rel
        if not path.is_file():
            failures.append(f"{label}:{file_rel} missing")
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except ValueError as exc:
            failures.append(f"{label}:{file_rel} invalid JSON: {exc}")
            continue
        kind = host.get("kind")
        if kind == "mcp":
            servers = data.get("mcpServers", {})
        elif kind == "opencode":
            mcp_section = data.get("mcp", {})
            servers = mcp_section.get("servers", {}) if dialect == "v2" else mcp_section
        else:
            failures.append(f"{label}:{host.get('label')} unknown kind {kind}")
            continue
        entry = servers.get("local-mcap") if isinstance(servers, dict) else None
        if not isinstance(entry, dict):
            failures.append(f"{label}:{file_rel} missing local-mcap")
            continue
        serialized = json.dumps(entry)
        if "mcp-launch.sh" not in serialized or "local-mcap" not in serialized:
            failures.append(f"{label}:{file_rel} local-mcap not launcher-routed")
            continue
        checked.append(f"{label}:{file_rel}")
    if failures:
        return False, "; ".join(failures)
    return True, "checked " + ", ".join(checked) if checked else f"{label}: no mcp surfaces"
