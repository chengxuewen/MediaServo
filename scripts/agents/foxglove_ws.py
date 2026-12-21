"""Minimal stdlib Foxglove WebSocket client (foxglove.sdk.v1).

Read-only client used by the local-mcap live tools. Handles WebSocket
handshake, masked client frames, fragmented/coalesced server frames,
ping/pong/close, advertise parsing and messageData framing without any
third-party dependency.
"""

import base64
import json
import os
import socket
import struct
import time
from urllib.parse import urlsplit

SUBPROTOCOL = "foxglove.sdk.v1"
CONNECT_TIMEOUT = 3.0
ADVERTISE_TIMEOUT = 3.0
HANDSHAKE_MAX_BYTES = 16 * 1024
MAX_FRAME_BYTES = 8 * 1024 * 1024
MAX_ADVERTISE_BYTES = 2 * 1024 * 1024
MAX_SCHEMA_BYTES = 1024 * 1024
MAX_ADVERTISE_CHANNELS = 256

OP_CONT = 0x0
OP_TEXT = 0x1
OP_BINARY = 0x2
OP_CLOSE = 0x8
OP_PING = 0x9
OP_PONG = 0xA


class FoxgloveError(Exception):
    """Base error for the live Foxglove client."""


class FoxgloveConnectError(FoxgloveError):
    """TCP/handshake/refusal error."""


class FoxgloveTimeoutError(FoxgloveError):
    """Handshake/advertise/read deadline expired."""


class FoxgloveClosedError(FoxgloveError):
    """Peer closed the WebSocket/socket."""


class FoxgloveProtocolError(FoxgloveError):
    """Malformed WebSocket frame or Foxglove protocol payload."""


def parse_ws_endpoint(url):
    """Return (host, port) for an already-validated loopback ws URL."""
    if not isinstance(url, str):
        raise FoxgloveConnectError("endpoint must be a string")
    try:
        parts = urlsplit(url)
        port = parts.port
    except ValueError as exc:
        raise FoxgloveConnectError(f"invalid endpoint: {exc}") from exc
    if parts.scheme != "ws" or not parts.hostname or port is None:
        raise FoxgloveConnectError(f"invalid websocket endpoint: {url}")
    return parts.hostname, port


def encode_frame(opcode, payload, mask=True):
    if isinstance(payload, str):
        payload = payload.encode("utf-8")
    header = bytes([0x80 | (opcode & 0x0F)])
    n = len(payload)
    mask_bit = 0x80 if mask else 0
    if n < 126:
        header += bytes([mask_bit | n])
    elif n < 65536:
        header += bytes([mask_bit | 126]) + struct.pack(">H", n)
    else:
        header += bytes([mask_bit | 127]) + struct.pack(">Q", n)
    if not mask:
        return header + payload
    key = os.urandom(4)
    masked = bytes(b ^ key[i % 4] for i, b in enumerate(payload))
    return header + key + masked


class FoxgloveClient:
    """One read-only WebSocket connection speaking foxglove.sdk.v1."""

    def __init__(self, sock, host, port, clock=time.monotonic):
        self.sock = sock
        self.host = host
        self.port = port
        self._clock = clock
        self._buf = bytearray()
        self._frag_opcode = None
        self._frag_buf = bytearray()
        self._closed = False

    @classmethod
    def connect(cls, endpoint, timeout=CONNECT_TIMEOUT, clock=time.monotonic):
        host, port = parse_ws_endpoint(endpoint)
        try:
            sock = socket.create_connection((host, port), timeout=timeout)
        except OSError as exc:
            raise FoxgloveConnectError(f"connect {endpoint}: {exc}") from exc
        try:
            deadline = clock() + timeout
            key = base64.b64encode(os.urandom(16)).decode("ascii")
            host_header = f"[{host}]" if ":" in host else host
            request = (
                f"GET / HTTP/1.1\r\nHost: {host_header}:{port}\r\n"
                "Upgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
                f"Sec-WebSocket-Protocol: {SUBPROTOCOL}\r\n\r\n"
            )
            remaining = deadline - clock()
            if remaining <= 0:
                raise FoxgloveTimeoutError("handshake timeout")
            sock.settimeout(remaining)
            try:
                sock.sendall(request.encode("ascii"))
            except OSError as exc:
                raise FoxgloveConnectError(f"handshake send failed: {exc}") from exc
            raw = bytearray()
            while b"\r\n\r\n" not in raw:
                remaining = deadline - clock()
                if remaining <= 0:
                    raise FoxgloveTimeoutError("handshake timeout")
                sock.settimeout(remaining)
                try:
                    chunk = sock.recv(4096)
                except (TimeoutError, socket.timeout) as exc:
                    raise FoxgloveTimeoutError("handshake timeout") from exc
                except OSError as exc:
                    raise FoxgloveConnectError(f"handshake recv failed: {exc}") from exc
                if not chunk:
                    raise FoxgloveConnectError("connection closed during handshake")
                raw.extend(chunk)
                if len(raw) > HANDSHAKE_MAX_BYTES:
                    raise FoxgloveProtocolError("handshake header too large")
            head, rest = bytes(raw).split(b"\r\n\r\n", 1)
            lines = head.split(b"\r\n")
            if not lines or len(lines[0].split(b" ")) < 2 or lines[0].split(b" ")[1] != b"101":
                raise FoxgloveConnectError(
                    f"websocket handshake rejected: {lines[0][:120]!r}"
                )
            headers = {}
            for line in lines[1:]:
                if b":" in line:
                    name, value = line.split(b":", 1)
                    headers[name.strip().lower()] = value.strip()
            protocols = [
                item.strip()
                for item in headers.get(b"sec-websocket-protocol", b"").split(b",")
            ]
            if SUBPROTOCOL.encode("ascii") not in protocols:
                raise FoxgloveConnectError(
                    f"websocket subprotocol {SUBPROTOCOL} not negotiated"
                )
            if headers.get(b"upgrade", b"").lower() != b"websocket":
                raise FoxgloveConnectError("websocket upgrade header missing")
            client = cls(sock, host, port, clock=clock)
            client._buf.extend(rest)
            return client
        except Exception:
            try:
                sock.close()
            except OSError:
                pass
            raise

    def close(self):
        if self._closed:
            return
        self._closed = True
        try:
            self.sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        try:
            self.sock.close()
        except OSError:
            pass

    def __enter__(self):
        return self

    def __exit__(self, *_exc):
        self.close()

    def _deadline_remaining(self, deadline):
        remaining = deadline - self._clock()
        if remaining <= 0:
            raise FoxgloveTimeoutError("read timeout")
        return remaining

    def _read_exact(self, n, deadline):
        while len(self._buf) < n:
            remaining = self._deadline_remaining(deadline)
            self.sock.settimeout(remaining)
            try:
                chunk = self.sock.recv(min(65536, max(4096, n - len(self._buf))))
            except (TimeoutError, socket.timeout) as exc:
                raise FoxgloveTimeoutError("read timeout") from exc
            except OSError as exc:
                raise FoxgloveClosedError(f"socket error: {exc}") from exc
            if not chunk:
                raise FoxgloveClosedError("websocket closed")
            self._buf.extend(chunk)
        out = bytes(self._buf[:n])
        del self._buf[:n]
        return out

    def send_frame(self, opcode, payload):
        if self._closed:
            raise FoxgloveClosedError("websocket closed")
        try:
            self.sock.sendall(encode_frame(opcode, payload, mask=True))
        except OSError as exc:
            raise FoxgloveClosedError(f"send failed: {exc}") from exc

    def send_json(self, obj):
        self.send_frame(
            OP_TEXT, json.dumps(obj, ensure_ascii=False, separators=(",", ":"))
        )

    def _recv_raw_frame(self, deadline):
        first = self._read_exact(2, deadline)
        b1, b2 = first[0], first[1]
        fin = bool(b1 & 0x80)
        if b1 & 0x70:
            raise FoxgloveProtocolError("reserved frame bits set")
        opcode = b1 & 0x0F
        masked = bool(b2 & 0x80)
        length = b2 & 0x7F
        if length == 126:
            length = struct.unpack(">H", self._read_exact(2, deadline))[0]
        elif length == 127:
            length = struct.unpack(">Q", self._read_exact(8, deadline))[0]
        if masked:
            raise FoxgloveProtocolError("masked server frame")
        if opcode in (OP_CLOSE, OP_PING, OP_PONG):
            if not fin or length > 125:
                raise FoxgloveProtocolError("invalid control frame")
        elif opcode not in (OP_CONT, OP_TEXT, OP_BINARY):
            raise FoxgloveProtocolError(f"unsupported opcode 0x{opcode:x}")
        if length > MAX_FRAME_BYTES:
            raise FoxgloveProtocolError(
                f"frame too large: {length} > {MAX_FRAME_BYTES}"
            )
        payload = self._read_exact(length, deadline) if length else b""
        return fin, opcode, payload

    def recv_message(self, deadline):
        """Return (opcode, payload) for one complete data message."""
        while True:
            fin, opcode, payload = self._recv_raw_frame(deadline)
            if opcode == OP_PING:
                self.send_frame(OP_PONG, payload)
                continue
            if opcode == OP_PONG:
                continue
            if opcode == OP_CLOSE:
                raise FoxgloveClosedError("websocket closed by peer")
            if opcode in (OP_TEXT, OP_BINARY):
                if self._frag_opcode is not None:
                    raise FoxgloveProtocolError(
                        "new data frame while fragmented message pending"
                    )
                if fin:
                    return opcode, payload
                self._frag_opcode = opcode
                self._frag_buf = bytearray(payload)
                if len(self._frag_buf) > MAX_FRAME_BYTES:
                    raise FoxgloveProtocolError("fragmented message too large")
                continue
            if opcode == OP_CONT:
                if self._frag_opcode is None:
                    raise FoxgloveProtocolError("continuation without start frame")
                self._frag_buf.extend(payload)
                if len(self._frag_buf) > MAX_FRAME_BYTES:
                    raise FoxgloveProtocolError("fragmented message too large")
                if fin:
                    out_opcode = self._frag_opcode
                    out_payload = bytes(self._frag_buf)
                    self._frag_opcode = None
                    self._frag_buf = bytearray()
                    return out_opcode, out_payload
                continue

    def read_advertise(self, deadline):
        """Read the initial advertise message and return normalized channels."""
        while True:
            opcode, payload = self.recv_message(deadline)
            if opcode != OP_TEXT:
                raise FoxgloveProtocolError("expected text advertise message")
            if len(payload) > MAX_ADVERTISE_BYTES:
                raise FoxgloveProtocolError("advertise message too large")
            try:
                message = json.loads(payload.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                raise FoxgloveProtocolError(f"invalid advertise JSON: {exc}") from exc
            if not isinstance(message, dict):
                raise FoxgloveProtocolError("advertise message must be an object")
            if message.get("op") != "advertise":
                continue
            return parse_advertise(message)

    def subscribe(self, subscriptions):
        self.send_json({"op": "subscribe", "subscriptions": subscriptions})


def parse_advertise(message):
    raw_channels = message.get("channels")
    if not isinstance(raw_channels, list):
        raise FoxgloveProtocolError("advertise channels must be a list")
    if len(raw_channels) > MAX_ADVERTISE_CHANNELS:
        raise FoxgloveProtocolError("too many advertised channels")
    seen_topics = set()
    seen_ids = set()
    channels = []
    for item in raw_channels:
        if not isinstance(item, dict):
            raise FoxgloveProtocolError("advertise channel must be an object")
        channel_id = item.get("id")
        topic = item.get("topic")
        if isinstance(channel_id, bool) or not isinstance(channel_id, int):
            raise FoxgloveProtocolError("advertise channel id must be an integer")
        if not isinstance(topic, str) or not topic:
            raise FoxgloveProtocolError("advertise channel topic must be a string")
        if topic in seen_topics or channel_id in seen_ids:
            raise FoxgloveProtocolError("duplicate advertised channel/topic")
        schema = item.get("schema")
        if schema is None:
            schema = ""
        if not isinstance(schema, str):
            raise FoxgloveProtocolError("advertise schema must be a string")
        try:
            schema_bytes = len(schema.encode("utf-8"))
        except UnicodeEncodeError as exc:
            raise FoxgloveProtocolError("advertise schema is not valid UTF-8") from exc
        if schema_bytes > MAX_SCHEMA_BYTES:
            raise FoxgloveProtocolError("advertise schema too large")
        schema_name = item.get("schemaName", "")
        schema_encoding = item.get("schemaEncoding", "")
        encoding = item.get("encoding", "")
        for field, value in (
            ("schemaName", schema_name),
            ("schemaEncoding", schema_encoding),
            ("encoding", encoding),
        ):
            if not isinstance(value, str):
                raise FoxgloveProtocolError(f"advertise {field} must be a string")
        for field, value in (
            ("topic", topic),
            ("schemaName", schema_name),
            ("schemaEncoding", schema_encoding),
            ("encoding", encoding),
        ):
            try:
                value.encode("utf-8")
            except UnicodeEncodeError as exc:
                raise FoxgloveProtocolError(
                    f"advertise {field} is not valid UTF-8"
                ) from exc
        seen_topics.add(topic)
        seen_ids.add(channel_id)
        channels.append({
            "id": channel_id,
            "topic": topic,
            "schema_name": schema_name,
            "schema_encoding": schema_encoding,
            "message_encoding": encoding,
            "schema": schema,
        })
    return channels


def decode_message_data(payload):
    """Decode a Foxglove binary messageData frame into (sub_id, log_time, data)."""
    if len(payload) < 13:
        raise FoxgloveProtocolError("short messageData frame")
    if payload[0] != 1:
        raise FoxgloveProtocolError(
            f"unexpected binary opcode 0x{payload[0]:x} (expected messageData 0x01)"
        )
    sub_id = struct.unpack_from("<I", payload, 1)[0]
    log_time = struct.unpack_from("<Q", payload, 5)[0]
    return sub_id, log_time, payload[13:]
