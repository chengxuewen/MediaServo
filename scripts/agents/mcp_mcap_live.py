"""Live Foxglove bridge read operations for local-mcap.

Only loopback ws endpoints configured via MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS
or passed explicitly as loopback URLs are allowed. Every connection is
read-only, single-shot and bounded by duration, message count and byte caps.
"""

import json
import os
import re
import time
from urllib.parse import urlsplit

from mcp_mcap_common import (
    DEFAULT_DURATION_MS,
    DEFAULT_LIMIT,
    LIVE_ENDPOINTS_ENV,
    LIVE_LEVELS,
    MAX_DURATION_MS,
    MAX_LIMIT,
    MAX_LIVE_MESSAGE_BYTES,
    MAX_LIVE_TOTAL_BYTES,
    fail,
    invalid,
    validate_int_arg,
)
from foxglove_ws import (
    CONNECT_TIMEOUT,
    OP_BINARY,
    FoxgloveClient,
    FoxgloveClosedError,
    FoxgloveError,
    FoxgloveProtocolError,
    FoxgloveTimeoutError,
    decode_message_data,
)

ENDPOINT_NAME_RE = re.compile(r"^[A-Za-z0-9_.-]+$")
LOG_TOPIC = "/diag/log"
ENDPOINT_HINT = (
    f"Hint: set {LIVE_ENDPOINTS_ENV}=name=ws://127.0.0.1:<port> "
    "(use an SSH local forward) and restart the MCP server."
)


def validate_loopback_ws_url(url):
    if not isinstance(url, str) or not url or url != url.strip():
        fail("access_denied", f"live endpoint not allowed: {url!r}", ENDPOINT_HINT)
    try:
        parts = urlsplit(url)
        port = parts.port
    except ValueError as exc:
        invalid(f"invalid live endpoint URL/port: {url}: {exc}")
    if (
        parts.scheme != "ws"
        or parts.username is not None
        or parts.password is not None
        or parts.path
        or parts.query
        or parts.fragment
    ):
        fail("access_denied", f"live endpoint not allowed: {url}", ENDPOINT_HINT)
    host = parts.hostname
    if host not in ("127.0.0.1", "::1") or port is None or port < 1 or port > 65535:
        if host in ("127.0.0.1", "::1"):
            invalid(f"invalid live endpoint port: {url}")
        fail("access_denied", f"live endpoint not allowed: {url}", ENDPOINT_HINT)
    if host == "127.0.0.1" and parts.netloc == f"127.0.0.1:{port}":
        return url
    if host == "::1" and parts.netloc.lower() == f"[::1]:{port}":
        return url
    fail("access_denied", f"live endpoint not allowed: {url}", ENDPOINT_HINT)


def parse_live_endpoints(raw=None):
    if raw is None:
        raw = os.environ.get(LIVE_ENDPOINTS_ENV, "")
    if raw == "":
        return {}
    if not isinstance(raw, str):
        invalid(f"{LIVE_ENDPOINTS_ENV} must be a string")
    endpoints = {}
    for part in raw.split(","):
        if not part.strip():
            invalid(f"{LIVE_ENDPOINTS_ENV} contains an empty entry")
        if "=" not in part:
            invalid(f"{LIVE_ENDPOINTS_ENV} entry must be name=url")
        name, url = part.split("=", 1)
        name = name.strip()
        url = url.strip()
        if not ENDPOINT_NAME_RE.match(name):
            invalid(f"invalid live endpoint name: {name!r}")
        if not url:
            invalid(f"{LIVE_ENDPOINTS_ENV} entry {name!r} has no URL")
        if name in endpoints:
            invalid(f"duplicate live endpoint name: {name!r}")
        endpoints[name] = validate_loopback_ws_url(url)
    return endpoints


def resolve_live_endpoint(endpoint=None):
    if endpoint is not None:
        if not isinstance(endpoint, str) or not endpoint.strip():
            invalid("endpoint must be a non-empty string")
        endpoint = endpoint.strip()
        if "://" in endpoint:
            return validate_loopback_ws_url(endpoint)
    endpoints = parse_live_endpoints()
    if endpoint is None:
        if len(endpoints) == 1:
            return next(iter(endpoints.values()))
        if not endpoints:
            invalid(
                f"no live endpoints configured; set {LIVE_ENDPOINTS_ENV}=name=ws://127.0.0.1:<port>"
            )
        invalid(
            "multiple live endpoints configured; pass endpoint name: "
            + ", ".join(sorted(endpoints))
        )
    if endpoint not in endpoints:
        configured = ", ".join(sorted(endpoints)) if endpoints else "<none>"
        invalid(f"unknown live endpoint {endpoint!r}; configured: {configured}")
    return endpoints[endpoint]


def _connect_and_channels(endpoint, timeout):
    url = resolve_live_endpoint(endpoint)
    clock = time.monotonic
    try:
        client = FoxgloveClient.connect(url, timeout=timeout, clock=clock)
    except FoxgloveTimeoutError as exc:
        fail("read_failed", f"live bridge handshake timeout: {url}: {exc}")
    except FoxgloveError as exc:
        fail("read_failed", f"live bridge connect failed: {url}: {exc}")
    return url, client, clock


def list_live_channels_data(endpoint=None, _timeout=CONNECT_TIMEOUT):
    url, client, clock = _connect_and_channels(endpoint, _timeout)
    try:
        with client:
            channels = client.read_advertise(clock() + _timeout)
    except FoxgloveTimeoutError as exc:
        fail("read_failed", f"live bridge advertise timeout: {url}: {exc}")
    except FoxgloveError as exc:
        fail("read_failed", f"live bridge advertise failed: {url}: {exc}")
    return {"endpoint": url, "channels": channels}


def _validate_read_args(topics, duration_ms, limit, min_level):
    if not isinstance(topics, list) or not topics:
        invalid("topics must be a non-empty list of strings")
    seen = set()
    for topic in topics:
        if not isinstance(topic, str) or not topic.strip():
            invalid("topics must be non-empty strings")
        if topic in seen:
            invalid(f"duplicate topic in topics: {topic!r}")
        seen.add(topic)
    duration_ms = validate_int_arg("duration_ms", duration_ms, 1)
    if duration_ms > MAX_DURATION_MS:
        invalid(f"duration_ms must be <= {MAX_DURATION_MS}")
    limit = validate_int_arg("limit", limit, 1)
    if limit > MAX_LIMIT:
        invalid(f"limit must be <= {MAX_LIMIT}")
    min_level_num = None
    if min_level is not None:
        if not isinstance(min_level, str) or min_level not in LIVE_LEVELS:
            invalid("min_level must be one of: debug, info, warn, error, fatal")
        min_level_num = LIVE_LEVELS[min_level]
    return duration_ms, limit, min_level_num


def _message_json_size(message):
    return len(json.dumps(message, ensure_ascii=False).encode("utf-8"))


def read_live_data(
    topics,
    endpoint=None,
    duration_ms=DEFAULT_DURATION_MS,
    limit=DEFAULT_LIMIT,
    min_level=None,
    _timeout=CONNECT_TIMEOUT,
):
    duration_ms, limit, min_level_num = _validate_read_args(
        topics, duration_ms, limit, min_level
    )
    url, client, clock = _connect_and_channels(endpoint, _timeout)
    try:
        with client:
            try:
                channels = client.read_advertise(clock() + _timeout)
            except FoxgloveTimeoutError as exc:
                fail("read_failed", f"live bridge advertise timeout: {url}: {exc}")
            except FoxgloveError as exc:
                fail("read_failed", f"live bridge advertise failed: {url}: {exc}")
            by_topic = {channel["topic"]: channel for channel in channels}
            missing = [topic for topic in topics if topic not in by_topic]
            if missing:
                available = ", ".join(sorted(by_topic)) or "<none>"
                invalid(
                    f"topics not advertised by bridge: {missing}; available: {available}"
                )
            selected = [by_topic[topic] for topic in topics]
            sub_map = {}
            subscriptions = []
            for sub_id, channel in enumerate(selected, start=1):
                sub_map[sub_id] = channel
                subscriptions.append({"id": sub_id, "channelId": channel["id"]})
            try:
                client.subscribe(subscriptions)
            except FoxgloveError as exc:
                fail("read_failed", f"live bridge subscribe failed: {url}: {exc}")
            deadline = clock() + duration_ms / 1000.0
            messages = []
            total_bytes = 0
            skipped_oversize = 0
            truncated = False
            truncated_by = None
            timed_out = False
            while True:
                if clock() >= deadline:
                    truncated = True
                    truncated_by = "duration"
                    timed_out = True
                    break
                try:
                    opcode, payload = client.recv_message(deadline)
                except FoxgloveTimeoutError:
                    truncated = True
                    truncated_by = "duration"
                    timed_out = True
                    break
                except FoxgloveClosedError as exc:
                    fail("read_failed", f"live bridge closed: {url}: {exc}")
                except FoxgloveProtocolError as exc:
                    fail("read_failed", f"invalid live frame: {url}: {exc}")
                except FoxgloveError as exc:
                    fail("read_failed", f"live bridge read failed: {url}: {exc}")
                if opcode != OP_BINARY:
                    continue
                try:
                    sub_id, log_time, data = decode_message_data(payload)
                except FoxgloveProtocolError as exc:
                    fail("read_failed", f"invalid live messageData: {url}: {exc}")
                channel = sub_map.get(sub_id)
                if channel is None:
                    continue
                if len(data) > MAX_LIVE_MESSAGE_BYTES:
                    skipped_oversize += 1
                    continue
                try:
                    decoded = json.loads(data.decode("utf-8"))
                    json.dumps(decoded, ensure_ascii=False).encode("utf-8")
                except (UnicodeDecodeError, UnicodeEncodeError, json.JSONDecodeError) as exc:
                    fail(
                        "payload_decode_error",
                        f"invalid JSON/UTF-8 payload for {channel['topic']}: {exc}",
                    )
                if min_level_num is not None and channel["topic"] == LOG_TOPIC:
                    if isinstance(decoded, dict):
                        level = decoded.get("level")
                        if (
                            isinstance(level, int)
                            and not isinstance(level, bool)
                            and 0 < level < min_level_num
                        ):
                            continue
                message = {
                    "channel_id": channel["id"],
                    "topic": channel["topic"],
                    "log_time_ns": log_time,
                    "payload": decoded,
                }
                message_bytes = _message_json_size(message)
                if message_bytes > MAX_LIVE_MESSAGE_BYTES:
                    skipped_oversize += 1
                    continue
                if total_bytes + message_bytes > MAX_LIVE_TOTAL_BYTES:
                    truncated = True
                    truncated_by = "bytes"
                    break
                messages.append(message)
                total_bytes += message_bytes
                if len(messages) >= limit:
                    truncated = True
                    truncated_by = "limit"
                    break
                if total_bytes >= MAX_LIVE_TOTAL_BYTES:
                    truncated = True
                    truncated_by = "bytes"
                    break
            return {
                "endpoint": url,
                "channels": selected,
                "messages": messages,
                "truncated": truncated,
                "truncated_by": truncated_by,
                "timed_out": timed_out,
                "skipped_oversize": skipped_oversize,
            }
    except FoxgloveTimeoutError as exc:
        fail("read_failed", f"live bridge timeout: {url}: {exc}")
