"""Mock Foxglove WebSocket bridge and helpers for local-mcap live selftests."""

import base64
import hashlib
import json
import socket
import struct
import threading
import time

from mcp.server.mcpserver.exceptions import ToolError

from foxglove_ws import MAX_ADVERTISE_BYTES, MAX_SCHEMA_BYTES
from mcp_mcap_common import LIVE_ENDPOINTS_ENV
from mcp_selftest_mcap_support import McpClient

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
    if mode == "bad_accept":
        accept = base64.b64encode(b"wrong-accept").decode()
    lines = ["HTTP/1.1 101 Switching Protocols", f"Sec-WebSocket-Accept: {accept}"]
    if mode != "bad_upgrade":
        lines += ["Upgrade: websocket", "Connection: Upgrade"]
    if mode != "no_subprotocol":
        lines.append("Sec-WebSocket-Protocol: foxglove.sdk.v1")
    conn.sendall(("\r\n".join(lines) + "\r\n\r\n").encode())
    return "closed" if mode == "bad_accept" else "ok"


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


def _free_port():
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port
