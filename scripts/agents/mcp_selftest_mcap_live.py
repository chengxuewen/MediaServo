"""Live Foxglove bridge selftest cases for local-mcap.

Uses a deterministic stdlib mock Foxglove WebSocket bridge (loopback only) plus
direct function tests and real MCP JSON-RPC clients.
"""

import base64
import hashlib
import json
import os
import socket
import struct
import threading
import time

import jsonschema
from mcp.server.mcpserver.exceptions import ToolError

from foxglove_ws import MAX_ADVERTISE_BYTES, MAX_FRAME_BYTES, MAX_SCHEMA_BYTES
from mcp_mcap_common import (
    LIVE_ENDPOINTS_ENV,
    MAX_LIVE_MESSAGE_BYTES,
    MAX_LIVE_TOTAL_BYTES,
)
from mcp_mcap_live import (
    _message_json_size,
    list_live_channels_data,
    parse_live_endpoints,
    read_live_data,
    resolve_live_endpoint,
)
from mcp_selftest_mcap_support import McpClient, check

WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

LOG_SCHEMA = json.dumps({
    "type": "object",
    "properties": {"level": {"type": "integer"}, "message": {"type": "string"}},
})
SYSTEM_SCHEMA = json.dumps({
    "type": "object",
    "properties": {"ts_wall": {"type": "number"}},
})
EVENT_SCHEMA = json.dumps({"type": "object", "properties": {}})


def default_channels():
    return [
        {
            "id": 1, "topic": "/diag/log", "encoding": "json",
            "schemaName": "foxglove.Log", "schemaEncoding": "jsonschema",
            "schema": LOG_SCHEMA,
        },
        {
            "id": 2, "topic": "/diag/system", "encoding": "json",
            "schemaName": "mediaservo.diag.System", "schemaEncoding": "jsonschema",
            "schema": SYSTEM_SCHEMA,
        },
        {
            "id": 3, "topic": "/diag/event", "encoding": "json",
            "schemaName": "mediaservo.diag.Event", "schemaEncoding": "jsonschema",
            "schema": EVENT_SCHEMA,
        },
    ]


def _server_channel(channel_id, topic, schema_name, schema):
    return {
        "id": channel_id, "topic": topic, "encoding": "json",
        "schemaName": schema_name, "schemaEncoding": "jsonschema",
        "schema": json.dumps(schema),
    }


def server_profile_channels(include_opt_in=False):
    empty_obj = {"type": "object", "properties": {}, "additionalProperties": True}
    channels = [
        _server_channel(1, "/diag/log", "foxglove.Log", {
            "type": "object",
            "properties": {"level": {"type": "integer"},
                           "message": {"type": "string"}},
            "additionalProperties": True,
        }),
        _server_channel(2, "/diag/system", "mediaservo.diag.System", {
            "type": "object", "properties": {"ts_wall": {"type": "number"}},
            "additionalProperties": True,
        }),
        _server_channel(3, "/diag/gpu", "mediaservo.diag.Gpu", empty_obj),
        _server_channel(4, "/diag/process", "mediaservo.diag.Process", empty_obj),
        _server_channel(5, "/diag/event", "mediaservo.diag.Event", empty_obj),
        _server_channel(6, "/diag/rooms", "mediaservo.diag.Rooms", {
            "type": "object",
            "properties": {"ts_ms": {"type": "integer"},
                           "rooms": {"type": "array"}},
            "required": ["ts_ms", "rooms"],
            "additionalProperties": True,
        }),
        _server_channel(7, "/diag/sfu", "mediaservo.diag.Sfu", {
            "type": "object",
            "properties": {"ts_ms": {"type": "integer"},
                           "streams": {"type": "array"}},
            "required": ["ts_ms", "streams"],
            "additionalProperties": True,
        }),
    ]
    if include_opt_in:
        channels += [
            _server_channel(8, "/diag/audit", "mediaservo.diag.Audit", {
                "type": "object", "properties": {"kind": {"type": "string"}},
                "required": ["kind"], "additionalProperties": True,
            }),
            _server_channel(9, "/diag/cred", "mediaservo.diag.Cred", {
                "type": "object", "properties": {"kind": {"type": "string"}},
                "required": ["kind"], "additionalProperties": True,
            }),
            _server_channel(10, "/diag/room/r1", "mediaservo.diag.RoomReplay", {
                "type": "object", "properties": {"id": {"type": "string"}},
                "required": ["id"], "additionalProperties": True,
            }),
        ]
    return channels


def _recv_exact(conn, n, timeout=2.0):
    conn.settimeout(timeout)
    buf = bytearray()
    while len(buf) < n:
        try:
            chunk = conn.recv(n - len(buf))
        except socket.timeout as exc:
            raise TimeoutError("timeout") from exc
        if not chunk:
            raise EOFError("closed")
        buf.extend(chunk)
    return bytes(buf)


def _read_frame(conn, timeout=1.0):
    first = _recv_exact(conn, 2, timeout)
    b1, b2 = first[0], first[1]
    fin = bool(b1 & 0x80)
    opcode = b1 & 0x0F
    masked = bool(b2 & 0x80)
    length = b2 & 0x7F
    if length == 126:
        length = struct.unpack(">H", _recv_exact(conn, 2, timeout))[0]
    elif length == 127:
        length = struct.unpack(">Q", _recv_exact(conn, 8, timeout))[0]
    key = _recv_exact(conn, 4, timeout) if masked else None
    payload = _recv_exact(conn, length, timeout) if length else b""
    if key:
        payload = bytes(b ^ key[i % 4] for i, b in enumerate(payload))
    return fin, opcode, payload


def _frame(opcode, payload, fin=True):
    if isinstance(payload, str):
        payload = payload.encode("utf-8")
    header = bytes([(0x80 if fin else 0) | (opcode & 0x0F)])
    n = len(payload)
    if n < 126:
        header += bytes([n])
    elif n < 65536:
        header += bytes([126]) + struct.pack(">H", n)
    else:
        header += bytes([127]) + struct.pack(">Q", n)
    return header + payload


def _handshake(conn, mode="ok"):
    raw = bytearray()
    while b"\r\n\r\n" not in raw:
        chunk = conn.recv(4096)
        if not chunk:
            raise EOFError("closed during handshake")
        raw.extend(chunk)
    head = bytes(raw).split(b"\r\n\r\n", 1)[0]
    headers = {}
    for line in head.split(b"\r\n")[1:]:
        if b":" in line:
            name, value = line.split(b":", 1)
            headers[name.strip().lower()] = value.strip()
    if mode == "close_mid":
        conn.sendall(b"HTTP/1.1 101 Switching")
        return "closed"
    if mode == "bad_status":
        conn.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
        return "closed"
    key = headers.get(b"sec-websocket-key", b"")
    accept = base64.b64encode(hashlib.sha1(key + WS_GUID.encode()).digest()).decode()
    lines = ["HTTP/1.1 101 Switching Protocols", f"Sec-WebSocket-Accept: {accept}"]
    if mode != "bad_upgrade":
        lines += ["Upgrade: websocket", "Connection: Upgrade"]
    if mode != "no_subprotocol":
        lines.append("Sec-WebSocket-Protocol: foxglove.sdk.v1")
    conn.sendall(("\r\n".join(lines) + "\r\n\r\n").encode())
    return "ok"


class MockBridge:
    def __init__(
        self,
        *, channels=None, handshake_mode="ok", advertise_mode="ok",
        messages=None, fragment_messages=False, coalesce_messages=False,
        ping_before_messages=False, hold_seconds=1.0, script=None,
    ):
        self.channels = default_channels() if channels is None else channels
        self.handshake_mode = handshake_mode
        self.advertise_mode = advertise_mode
        self.messages = messages or []
        self.fragment_messages = fragment_messages
        self.coalesce_messages = coalesce_messages
        self.ping_before_messages = ping_before_messages
        self.hold_seconds = hold_seconds
        self.script = script
        self.listener = socket.socket()
        self.listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.listener.bind(("127.0.0.1", 0))
        self.listener.listen(16)
        self.port = self.listener.getsockname()[1]
        self.url = f"ws://127.0.0.1:{self.port}"
        self._stop = threading.Event()
        self._lock = threading.Lock()
        self._threads = []
        self.errors = []
        self.connections = 0
        self.active = 0
        self.subscribe_requests = []
        self.got_pong = None
        self._accept_thread = threading.Thread(target=self._accept_loop, daemon=True)
        self._accept_thread.start()

    def _accept_loop(self):
        self.listener.settimeout(0.05)
        while not self._stop.is_set():
            try:
                conn, _ = self.listener.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            thread = threading.Thread(target=self._handle, args=(conn,), daemon=True)
            thread.start()
            self._threads.append(thread)

    def _handle(self, conn):
        with self._lock:
            self.connections += 1
            self.active += 1
        try:
            if self.script is not None:
                self.script(self, conn)
            else:
                self._default_script(conn)
        except Exception as exc:  # script/connection error is a test failure detail
            if not self._stop.is_set():
                with self._lock:
                    self.errors.append(repr(exc))
        finally:
            with self._lock:
                self.active -= 1
            try:
                conn.close()
            except OSError:
                pass

    def send_advertise(self, conn):
        mode = self.advertise_mode
        if mode == "silent":
            return
        channels = self.channels
        if mode == "duplicate":
            channels = channels + [channels[0]]
        if mode == "empty":
            channels = []
        if mode == "oversize_schema":
            channels = [dict(channels[0], schema="x" * (MAX_SCHEMA_BYTES + 10))]
        if mode == "bad_json":
            conn.sendall(_frame(1, b"not-json"))
            return
        payload = json.dumps({"op": "advertise", "channels": channels}).encode()
        if mode == "oversize":
            payload = json.dumps({
                "op": "advertise",
                "channels": channels,
                "pad": "x" * (MAX_ADVERTISE_BYTES + 10),
            }).encode()
        if mode == "fragmented":
            half = len(payload) // 2
            conn.sendall(_frame(1, payload[:half], fin=False))
            conn.sendall(_frame(9, b"mid-ping"))
            conn.sendall(_frame(0, payload[half:], fin=True))
            return
        conn.sendall(_frame(1, payload))

    def read_subscribe(self, conn, timeout=1.0):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                _fin, opcode, payload = _read_frame(
                    conn, timeout=max(0.01, deadline - time.time())
                )
            except (TimeoutError, EOFError, OSError):
                return None
            if opcode == 8:
                return None
            if opcode != 1:
                continue
            try:
                message = json.loads(payload.decode())
            except (UnicodeDecodeError, json.JSONDecodeError):
                continue
            if message.get("op") == "subscribe":
                return message
        return None

    def _message_frame(self, sub_id, log_time, payload):
        body = payload if isinstance(payload, bytes) else json.dumps(
            payload, ensure_ascii=False
        ).encode("utf-8")
        frame_payload = bytes([1]) + struct.pack("<I", sub_id) + struct.pack(
            "<Q", log_time
        ) + body
        if not self.fragment_messages:
            return _frame(2, frame_payload)
        half = max(1, len(frame_payload) // 2)
        return (
            _frame(2, frame_payload[:half], fin=False)
            + _frame(0, frame_payload[half:], fin=True)
        )

    def send_messages(self, conn, subscribe_message):
        by_channel = {}
        for sub in subscribe_message.get("subscriptions", []):
            by_channel[int(sub["channelId"])] = int(sub["id"])
        topic_to_channel = {ch["topic"]: ch["id"] for ch in self.channels}
        frames = []
        for item in self.messages:
            topic, log_time, payload = item
            channel_id = topic_to_channel.get(topic)
            sub_id = by_channel.get(channel_id)
            if sub_id is None:
                continue
            frames.append(self._message_frame(sub_id, log_time, payload))
        if not frames:
            return
        try:
            if self.coalesce_messages:
                conn.sendall(b"".join(frames))
            else:
                for frame in frames:
                    conn.sendall(frame)
        except OSError:
            return

    def hold(self, conn):
        deadline = time.time() + self.hold_seconds
        while time.time() < deadline and not self._stop.is_set():
            try:
                _fin, opcode, _payload = _read_frame(
                    conn, timeout=min(0.1, max(0.01, deadline - time.time()))
                )
            except TimeoutError:
                continue
            except (EOFError, OSError):
                return
            if opcode == 8:
                return

    def _default_script(self, conn):
        if _handshake(conn, self.handshake_mode) != "ok":
            return
        self.send_advertise(conn)
        if self.advertise_mode == "silent":
            self.hold(conn)
            return
        subscribe = self.read_subscribe(conn, timeout=0.6)
        if subscribe is None:
            return
        with self._lock:
            self.subscribe_requests.append(subscribe)
        if self.ping_before_messages:
            conn.sendall(_frame(9, b"ping-test"))
            try:
                _fin, opcode, payload = _read_frame(conn, timeout=0.6)
                if opcode == 10:
                    self.got_pong = payload
            except (TimeoutError, EOFError, OSError):
                return
        self.send_messages(conn, subscribe)
        self.hold(conn)

    def stop(self):
        self._stop.set()
        try:
            self.listener.close()
        except OSError:
            pass
        for thread in self._threads:
            thread.join(timeout=1.0)
        self._accept_thread.join(timeout=1.0)


def _error_code(fn):
    try:
        fn()
    except ToolError as exc:
        try:
            payload = json.loads(str(exc))
        except ValueError:
            return f"non-json:{exc}"
        return (payload.get("error") or {}).get("code")
    except Exception as exc:
        return f"unexpected:{type(exc).__name__}:{exc}"
    return None


def _client_with_env(ctx, extra):
    env = dict(ctx.main_env)
    env.pop(LIVE_ENDPOINTS_ENV, None)
    env.update(extra)
    client = McpClient(env)
    ctx.extra_clients.append(client)
    return client


def check_live_endpoint_parsing():
    parsed = parse_live_endpoints(" server = ws://127.0.0.1:8765 , host=ws://[::1]:8766 ")
    check(
        "13 live endpoint env valid map + ipv6",
        parsed.get("server") == "ws://127.0.0.1:8765"
        and parsed.get("host") == "ws://[::1]:8766",
        parsed,
    )
    check("13 live endpoint env empty map", parse_live_endpoints("") == {}, "not empty")
    invalid_raw = [
        ",a=ws://127.0.0.1:1",
        "a=ws://127.0.0.1:1,",
        "a",
        "=ws://127.0.0.1:1",
        "a=",
        "a=ws://127.0.0.1:1,a=ws://127.0.0.1:2",
        "bad name=ws://127.0.0.1:1",
        "a=ws://127.0.0.1:0",
        "a=ws://127.0.0.1:65536",
        "a=ws://127.0.0.1",
    ]
    bad_codes = {raw: _error_code(lambda r=raw: parse_live_endpoints(r)) for raw in invalid_raw}
    check(
        "13 live endpoint env syntax negatives",
        all(code == "invalid_argument" for code in bad_codes.values()),
        bad_codes,
    )
    denied_raw = [
        "a=ws://localhost:8765",
        "a=ws://127.0.0.2:8765",
        "a=ws://0.0.0.0:8765",
        "a=ws://[::ffff:127.0.0.1]:8765",
        "a=http://127.0.0.1:8765",
        "a=wss://127.0.0.1:8765",
        "a=ws://user:pass@127.0.0.1:8765",
        "a=ws://127.0.0.1:8765/path",
        "a=ws://127.0.0.1:8765?x=1",
    ]
    denied_codes = {raw: _error_code(lambda r=raw: parse_live_endpoints(r)) for raw in denied_raw}
    check(
        "13 live endpoint env non-loopback denied",
        all(code == "access_denied" for code in denied_codes.values()),
        denied_codes,
    )
    os.environ.pop(LIVE_ENDPOINTS_ENV, None)
    only = parse_live_endpoints("only=ws://127.0.0.1:1")
    check(
        "13 live endpoint single map accepted",
        only == {"only": "ws://127.0.0.1:1"},
        only,
    )
    os.environ[LIVE_ENDPOINTS_ENV] = "typo=ws://localhost:8765"
    try:
        resolved = resolve_live_endpoint("ws://127.0.0.1:1234")
        check(
            "13 explicit loopback URL independent of bad env entry",
            resolved == "ws://127.0.0.1:1234",
            resolved,
        )
    finally:
        os.environ.pop(LIVE_ENDPOINTS_ENV, None)


def check_live_mock_bridge():
    bridge = MockBridge(messages=[
        ("/diag/log", 1000, {"level": 3, "message": "hello"}),
        ("/diag/system", 2000, {"ts_wall": 1.5}),
    ])
    try:
        listed = list_live_channels_data(bridge.url)
        schema_ok = all(
            isinstance(channel.get("schema"), str)
            and isinstance(json.loads(channel["schema"]), dict)
            for channel in listed["channels"]
        )
        check(
            "13 list_live_channels advertises channels + schema",
            len(listed["channels"]) == 3
            and schema_ok
            and bridge.subscribe_requests == [],
            listed,
        )
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=500, limit=1
        )
        msg = result["messages"][0] if result["messages"] else {}
        check(
            "13 read_live returns bounded messageData fields",
            result["endpoint"] == bridge.url
            and len(result["messages"]) == 1
            and msg.get("topic") == "/diag/system"
            and msg.get("channel_id") == 2
            and msg.get("log_time_ns") == 2000
            and "publish_time_ns" not in msg
            and msg.get("payload") == {"ts_wall": 1.5}
            and result["truncated"] is True
            and result["truncated_by"] == "limit"
            and result["timed_out"] is False
            and result["skipped_oversize"] == 0,
            result,
        )
        check(
            "13 read_live sends subscribe after advertise",
            len(bridge.subscribe_requests) >= 1
            and bridge.subscribe_requests[-1].get("op") == "subscribe",
            bridge.subscribe_requests,
        )
        unknown = _error_code(lambda: read_live_data(
            ["/no/such"], endpoint=bridge.url, duration_ms=200, limit=1
        ))
        check("13 read_live unknown topic invalid", unknown == "invalid_argument", unknown)
        for calls, label in (
            (lambda: read_live_data([], endpoint=bridge.url), "empty topics"),
            (lambda: read_live_data(["/diag/system", "/diag/system"], endpoint=bridge.url),
             "duplicate topics"),
            (lambda: read_live_data(["/diag/system"], endpoint=bridge.url, duration_ms=0),
             "duration zero"),
            (lambda: read_live_data(["/diag/system"], endpoint=bridge.url, limit=0),
             "limit zero"),
            (lambda: read_live_data(
                ["/diag/system"], endpoint=bridge.url, min_level="loud"
            ), "bad min_level"),
        ):
            code = _error_code(calls)
            check(f"13 read_live invalid arg {label}", code == "invalid_argument", code)
    finally:
        bridge.stop()
    check(
        "13 mock bridge no unexpected script errors",
        bridge.errors == [],
        bridge.errors,
    )


def check_live_filters_and_bounds():
    bridge = MockBridge(messages=[
        ("/diag/log", 1, {"level": 0, "message": "plain"}),
        ("/diag/log", 2, {"level": 1, "message": "debug"}),
        ("/diag/log", 3, {"level": 2, "message": "info"}),
        ("/diag/log", 4, {"level": 3, "message": "warn"}),
        ("/diag/log", 5, {"level": 4, "message": "error"}),
        ("/diag/log", 6, {"level": 5, "message": "fatal"}),
        ("/diag/log", 7, {"level": "weird", "message": "non-int"}),
        ("/diag/log", 8, {"message": "missing"}),
        ("/diag/system", 9, {"ts_wall": 9}),
    ], hold_seconds=2.0)
    try:
        result = read_live_data(
            ["/diag/log", "/diag/system"],
            endpoint=bridge.url,
            duration_ms=150,
            limit=20,
            min_level="warn",
        )
        log_levels = [
            m["payload"].get("level")
            for m in result["messages"] if m["topic"] == "/diag/log"
        ]
        has_system = any(m["topic"] == "/diag/system" for m in result["messages"])
        check(
            "13 min_level warn filters numeric log levels only",
            log_levels == [0, 3, 4, 5, "weird", None]
            and has_system
            and result["timed_out"] is True
            and result["truncated_by"] == "duration",
            result,
        )
    finally:
        bridge.stop()

    oversize = {"pad": "x" * (MAX_LIVE_MESSAGE_BYTES + 10)}
    bridge = MockBridge(messages=[
        ("/diag/system", 1, oversize),
        ("/diag/system", 2, {"ts_wall": 2}),
    ])
    try:
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=200, limit=5
        )
        check(
            "13 oversize message skipped and counted",
            result["skipped_oversize"] == 1
            and len(result["messages"]) == 1
            and result["messages"][0]["payload"] == {"ts_wall": 2},
            result,
        )
    finally:
        bridge.stop()

    def sized_message(log_time, nbytes):
        # Adjust padding so the serialized message object is exactly nbytes.
        base = {"channel_id": 2, "topic": "/diag/system", "log_time_ns": log_time, "payload": {"pad": ""}}
        pad_len = nbytes - _message_json_size(base)
        return {"pad": "x" * pad_len}

    exact_payload = sized_message(10, MAX_LIVE_MESSAGE_BYTES)
    too_big_payload = sized_message(11, MAX_LIVE_MESSAGE_BYTES + 1)
    check(
        "13 sized_message helper exact boundary",
        _message_json_size({
            "channel_id": 2,
            "topic": "/diag/system",
            "log_time_ns": 10,
            "payload": exact_payload,
        }) == MAX_LIVE_MESSAGE_BYTES,
        "",
    )
    bridge = MockBridge(messages=[
        ("/diag/system", 10, exact_payload),
        ("/diag/system", 11, too_big_payload),
    ])
    try:
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=150, limit=5
        )
        check(
            "13 single message 1MiB exact boundary and oversize",
            len(result["messages"]) == 1
            and result["messages"][0]["log_time_ns"] == 10
            and result["skipped_oversize"] == 1,
            result,
        )
    finally:
        bridge.stop()

    cap_payload = sized_message(20, MAX_LIVE_MESSAGE_BYTES)
    bridge = MockBridge(messages=[
        ("/diag/system", 20 + idx, cap_payload) for idx in range(6)
    ], hold_seconds=2.0)
    try:
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=500, limit=20
        )
        total = sum(_message_json_size(m) for m in result["messages"])
        check(
            "13 total 4MiB byte cap stops deterministically",
            len(result["messages"]) == 4
            and total == MAX_LIVE_TOTAL_BYTES
            and result["truncated"] is True
            and result["truncated_by"] == "bytes"
            and result["timed_out"] is False,
            result,
        )
    finally:
        bridge.stop()

    # limit wins over bytes when the same message hits both caps.
    bridge = MockBridge(messages=[
        ("/diag/system", 30, {"ts_wall": 30}),
    ])
    try:
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=150, limit=1
        )
        check(
            "13 limit priority over duration",
            result["truncated_by"] == "limit"
            and result["timed_out"] is False
            and len(result["messages"]) == 1,
            result,
        )
    finally:
        bridge.stop()


def check_live_protocol_robustness():
    # Handshake failures.
    for mode in ("bad_status", "no_subprotocol", "bad_upgrade", "close_mid"):
        bridge = MockBridge(handshake_mode=mode)
        try:
            code = _error_code(lambda: list_live_channels_data(
                bridge.url, _timeout=0.3
            ))
            check(f"13 handshake {mode} maps read_failed", code == "read_failed", code)
        finally:
            bridge.stop()

    # Advertise protocol failures.
    for mode in ("bad_json", "duplicate", "oversize", "oversize_schema"):
        bridge = MockBridge(advertise_mode=mode)
        try:
            code = _error_code(lambda: list_live_channels_data(
                bridge.url, _timeout=0.5
            ))
            check(f"13 advertise {mode} maps read_failed", code == "read_failed", code)
        finally:
            bridge.stop()
    bridge = MockBridge(advertise_mode="empty")
    try:
        listed = list_live_channels_data(bridge.url, _timeout=0.5)
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=100
        ))
        check(
            "13 empty advertise lists none and read rejects topic",
            listed["channels"] == [] and code == "invalid_argument",
            (listed, code),
        )
    finally:
        bridge.stop()
    bridge = MockBridge(channels=[
        dict(default_channels()[0], schema="\ud800"),
    ])
    try:
        code = _error_code(lambda: list_live_channels_data(
            bridge.url, _timeout=0.5
        ))
        check("13 surrogate advertise schema maps read_failed",
              code == "read_failed", code)
    finally:
        bridge.stop()
    bridge = MockBridge(advertise_mode="silent")
    try:
        code = _error_code(lambda: list_live_channels_data(bridge.url, _timeout=0.2))
        check("13 advertise timeout maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()
    closed_port = _free_port()
    code = _error_code(lambda: list_live_channels_data(
        f"ws://127.0.0.1:{closed_port}", _timeout=0.3
    ))
    check("13 connection refused maps read_failed", code == "read_failed", code)

    # Fragmented/coalesced/ping frames.
    bridge = MockBridge(messages=[("/diag/system", 100, {"ts_wall": 1})],
                        fragment_messages=True)
    try:
        result = read_live_data(["/diag/system"], endpoint=bridge.url,
                                duration_ms=300, limit=1)
        check("13 fragmented messageData reassembled",
              len(result["messages"]) == 1 and result["messages"][0]["log_time_ns"] == 100,
              result)
    finally:
        bridge.stop()
    bridge = MockBridge(messages=[
        ("/diag/system", 101, {"ts_wall": 1}),
        ("/diag/system", 102, {"ts_wall": 2}),
    ], coalesce_messages=True)
    try:
        result = read_live_data(["/diag/system"], endpoint=bridge.url,
                                duration_ms=300, limit=2)
        check("13 coalesced frames both decoded",
              [m["log_time_ns"] for m in result["messages"]] == [101, 102],
              result)
    finally:
        bridge.stop()
    bridge = MockBridge(messages=[("/diag/system", 103, {"ts_wall": 3})],
                        advertise_mode="fragmented")
    try:
        listed = list_live_channels_data(bridge.url, _timeout=0.5)
        check("13 fragmented advertise with interleaved ping",
              len(listed["channels"]) == 3, listed)
    finally:
        bridge.stop()
    bridge = MockBridge(messages=[("/diag/system", 104, {"ts_wall": 4})],
                        ping_before_messages=True)
    try:
        result = read_live_data(["/diag/system"], endpoint=bridge.url,
                                duration_ms=300, limit=1)
        check("13 ping answered with pong before messages",
              len(result["messages"]) == 1 and bridge.got_pong == b"ping-test",
              (result, bridge.got_pong))
    finally:
        bridge.stop()

    # Malformed frames / payloads / close.
    def custom_script(actions):
        def script(bridge, conn):
            if _handshake(conn) != "ok":
                return
            bridge.send_advertise(conn)
            sub = bridge.read_subscribe(conn, timeout=0.6)
            if sub is None:
                return
            actions(bridge, conn, sub)
        return script

    def short_frame_script(bridge, conn, _sub):
        conn.sendall(_frame(2, b"\x01\x00"))
    bridge = MockBridge(script=custom_script(short_frame_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 short messageData maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()

    def bad_message_opcode_script(bridge, conn, sub):
        conn.sendall(_frame(2, b"\x02" + struct.pack("<I", 1) + struct.pack("<Q", 1)))
    bridge = MockBridge(script=custom_script(bad_message_opcode_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 bad messageData opcode maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()

    def bad_json_script(bridge, conn, sub):
        sub_id = sub["subscriptions"][0]["id"]
        frame = bytes([1]) + struct.pack("<I", sub_id) + struct.pack("<Q", 1) + b"not-json"
        conn.sendall(_frame(2, frame))
    bridge = MockBridge(script=custom_script(bad_json_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 invalid JSON payload maps payload_decode_error",
              code == "payload_decode_error", code)
    finally:
        bridge.stop()

    def bad_utf8_script(bridge, conn, sub):
        sub_id = sub["subscriptions"][0]["id"]
        frame = bytes([1]) + struct.pack("<I", sub_id) + struct.pack("<Q", 1) + b"\xff\xfe"
        conn.sendall(_frame(2, frame))
    bridge = MockBridge(script=custom_script(bad_utf8_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 invalid UTF-8 payload maps payload_decode_error",
              code == "payload_decode_error", code)
    finally:
        bridge.stop()

    def surrogate_payload_script(bridge, conn, sub):
        sub_id = sub["subscriptions"][0]["id"]
        body = json.dumps({"message": "\ud800"}).encode("ascii")
        frame = bytes([1]) + struct.pack("<I", sub_id) + struct.pack("<Q", 1) + body
        conn.sendall(_frame(2, frame))
    bridge = MockBridge(script=custom_script(surrogate_payload_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 surrogate JSON payload maps payload_decode_error",
              code == "payload_decode_error", code)
    finally:
        bridge.stop()

    def close_script(bridge, conn, _sub):
        conn.close()
    bridge = MockBridge(script=custom_script(close_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 close after subscribe maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()

    def illegal_opcode_script(bridge, conn, _sub):
        conn.sendall(_frame(0x3, b"bad"))
    bridge = MockBridge(script=custom_script(illegal_opcode_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 illegal opcode maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()

    def giant_frame_script(bridge, conn, _sub):
        # Header only: length exceeds MAX_FRAME_BYTES; client must reject before reading.
        header = bytes([0x82, 127]) + struct.pack(">Q", MAX_FRAME_BYTES + 1)
        conn.sendall(header)
    bridge = MockBridge(script=custom_script(giant_frame_script))
    try:
        code = _error_code(lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        ))
        check("13 oversized frame maps read_failed", code == "read_failed", code)
    finally:
        bridge.stop()


def check_live_server_profile():
    default = server_profile_channels(False)
    bridge = MockBridge(
        channels=default,
        messages=[
            ("/diag/rooms", 800, {"ts_ms": 800, "rooms": []}),
            ("/diag/sfu", 801, {"ts_ms": 801, "streams": []}),
        ],
    )
    try:
        listed = list_live_channels_data(bridge.url, _timeout=0.5)
        topics = {c["topic"] for c in listed["channels"]}
        result = read_live_data(
            ["/diag/rooms", "/diag/sfu"], endpoint=bridge.url,
            duration_ms=250, limit=2,
        )
        schema_ok = True
        by_topic = {c["topic"]: c for c in listed["channels"]}
        for message in result["messages"]:
            try:
                jsonschema.validate(
                    message["payload"],
                    json.loads(by_topic[message["topic"]]["schema"]),
                )
            except Exception:
                schema_ok = False
        check(
            "15 server profile default 7 channels + schema validation",
            len(listed["channels"]) == 7
            and topics == {"/diag/log", "/diag/system", "/diag/gpu",
                           "/diag/process", "/diag/event", "/diag/rooms",
                           "/diag/sfu"}
            and len(result["messages"]) == 2
            and schema_ok,
            (topics, result),
        )
        missing = _error_code(lambda: read_live_data(
            ["/diag/audit"], endpoint=bridge.url, duration_ms=150, limit=1
        ))
        check(
            "15 server non-opted-in sensitive channel hidden",
            missing == "invalid_argument",
            missing,
        )
    finally:
        bridge.stop()
    check("15 server default mock errors", bridge.errors == [], bridge.errors)

    opted = server_profile_channels(True)
    bridge = MockBridge(
        channels=opted,
        messages=[
            ("/diag/audit", 810, {"kind": "login"}),
            ("/diag/room/r1", 811, {"id": "r1"}),
        ],
    )
    try:
        listed = list_live_channels_data(bridge.url, _timeout=0.5)
        by_topic = {c["topic"]: c for c in listed["channels"]}
        result = read_live_data(
            ["/diag/audit", "/diag/room/r1"], endpoint=bridge.url,
            duration_ms=250, limit=2,
        )
        schema_ok = True
        for message in result["messages"]:
            try:
                jsonschema.validate(
                    message["payload"],
                    json.loads(by_topic[message["topic"]]["schema"]),
                )
            except Exception:
                schema_ok = False
        check(
            "15 server opt-in audit/cred/room replay + dynamic channel",
            len(listed["channels"]) == 10
            and {"/diag/audit", "/diag/cred", "/diag/room/r1"} <= set(by_topic)
            and len(result["messages"]) == 2
            and schema_ok,
            (list(by_topic), result),
        )
    finally:
        bridge.stop()
    check("15 server opt-in mock errors", bridge.errors == [], bridge.errors)


def check_live_mcp_and_multi_endpoint(ctx):
    no_env_client = _client_with_env(ctx, {})
    no_env_resp = no_env_client.call_tool("list_live_channels", {})
    check(
        "14 MCP no live endpoint config isError invalid_argument",
        no_env_client.tool_error_code(no_env_resp) == "invalid_argument",
        no_env_client.tool_result_text(no_env_resp),
    )
    bridge = MockBridge(messages=[
        ("/diag/log", 500, {"level": 3, "message": "live warn"}),
        ("/diag/system", 501, {"ts_wall": 5}),
    ])
    try:
        client = _client_with_env(ctx, {
            LIVE_ENDPOINTS_ENV: f"only={bridge.url}",
        })
        listed = client.tool_json("list_live_channels")
        check(
            "14 MCP list_live_channels default endpoint",
            listed.get("endpoint") == bridge.url
            and len(listed.get("channels", [])) == 3,
            listed,
        )
        response = client.call_tool("read_live", {
            "topics": ["/diag/system"],
            "duration_ms": 400,
            "limit": 1,
        })
        result = (response.get("result") or {})
        payload = json.loads(client.tool_result_text(response))
        check(
            "14 MCP read_live JSON-RPC result",
            result.get("isError") is not True
            and payload["messages"][0]["payload"] == {"ts_wall": 5}
            and payload["truncated_by"] == "limit",
            payload,
        )
        bad = client.call_tool("list_live_channels", {"endpoint": "missing"})
        check(
            "14 MCP unknown endpoint isError invalid_argument",
            client.tool_error_code(bad) == "invalid_argument",
            client.tool_result_text(bad),
        )
        no_topics = client.call_tool("read_live", {})
        result_missing = (no_topics.get("result") or {})
        check(
            "14 MCP read_live missing topics rejected without traceback",
            result_missing.get("isError") is True
            and "Traceback" not in client.tool_result_text(no_topics),
            no_topics,
        )
    finally:
        bridge.stop()
    check("14 primary mock bridge script errors", bridge.errors == [], bridge.errors)

    bridge_a = MockBridge(messages=[("/diag/system", 600, {"ts_wall": 6})])
    bridge_b = MockBridge(messages=[("/diag/system", 601, {"ts_wall": 7})])
    down_port = _free_port()
    try:
        client = _client_with_env(ctx, {
            LIVE_ENDPOINTS_ENV: (
                f"a={bridge_a.url}, b={bridge_b.url}, "
                f"down=ws://127.0.0.1:{down_port}"
            ),
        })
        a_list = client.tool_json("list_live_channels", {"endpoint": "a"})
        b_list = client.tool_json("list_live_channels", {"endpoint": "b"})
        check(
            "14 multi-endpoint by-name selection",
            a_list.get("endpoint") == bridge_a.url
            and b_list.get("endpoint") == bridge_b.url
            and len(a_list.get("channels", [])) == 3
            and len(b_list.get("channels", [])) == 3,
            (a_list.get("endpoint"), b_list.get("endpoint")),
        )
        no_endpoint = client.call_tool("list_live_channels", {})
        check(
            "14 multiple endpoints require explicit name",
            client.tool_error_code(no_endpoint) == "invalid_argument",
            client.tool_result_text(no_endpoint),
        )
        down_resp = client.call_tool("read_live", {
            "topics": ["/diag/system"], "endpoint": "down",
            "duration_ms": 200, "limit": 1,
        })
        check(
            "14 down endpoint maps read_failed",
            client.tool_error_code(down_resp) == "read_failed",
            client.tool_result_text(down_resp),
        )
        a_result = client.tool_json("read_live", {
            "topics": ["/diag/system"], "endpoint": "a",
            "duration_ms": 300, "limit": 1,
        })
        check(
            "14 failed endpoint does not affect other target",
            len(a_result.get("messages", [])) == 1
            and a_result["messages"][0]["payload"] == {"ts_wall": 6},
            a_result,
        )
        direct_denied = client.call_tool("list_live_channels", {
            "endpoint": "ws://localhost:8765",
        })
        check(
            "14 MCP direct non-loopback URL denied",
            client.tool_error_code(direct_denied) == "access_denied",
            client.tool_result_text(direct_denied),
        )
    finally:
        bridge_a.stop()
        bridge_b.stop()
    check(
        "14 multi endpoint mock script errors",
        bridge_a.errors == [] and bridge_b.errors == [],
        (bridge_a.errors, bridge_b.errors),
    )


def check_live_resource_cleanup():
    bridge = MockBridge(messages=[("/diag/system", 700, {"ts_wall": 7})])
    try:
        start_fds = len(os.listdir("/proc/self/fd")) if os.path.isdir("/proc/self/fd") else None
        for _ in range(10):
            list_live_channels_data(bridge.url, _timeout=0.5)
            read_live_data(["/diag/system"], endpoint=bridge.url,
                           duration_ms=150, limit=1)
        deadline = time.time() + 2.0
        while time.time() < deadline and bridge.active > 0:
            time.sleep(0.02)
        end_fds = len(os.listdir("/proc/self/fd")) if os.path.isdir("/proc/self/fd") else None
        fd_ok = start_fds is None or end_fds is None or end_fds <= start_fds + 2
        check(
            "14 repeated calls close sockets and do not leak fds",
            bridge.active == 0 and fd_ok and bridge.errors == [],
            (bridge.active, start_fds, end_fds, bridge.errors),
        )
    finally:
        bridge.stop()


def check_live(ctx):
    check_live_endpoint_parsing()
    check_live_mock_bridge()
    check_live_filters_and_bounds()
    check_live_protocol_robustness()
    check_live_server_profile()
    check_live_mcp_and_multi_endpoint(ctx)
    check_live_resource_cleanup()


def _free_port():
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port
