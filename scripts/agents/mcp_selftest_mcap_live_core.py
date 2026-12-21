"""Core live read selftests: endpoint parsing, mock happy path, bounds/filters."""

import json
import os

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
from mcp_selftest_mcap_live_bridge import MockBridge, _error_code
from mcp_selftest_mcap_support import check


def _check_endpoint_maps():
    parsed = parse_live_endpoints(
        " server = ws://127.0.0.1:8765 , host=ws://[::1]:8766 "
    )
    check(
        "13 live endpoint env valid map + ipv6",
        parsed.get("server") == "ws://127.0.0.1:8765"
        and parsed.get("host") == "ws://[::1]:8766",
        parsed,
    )
    check("13 live endpoint env empty map",
          parse_live_endpoints("") == {}, "not empty")
    only = parse_live_endpoints("only=ws://127.0.0.1:1")
    check("13 live endpoint single map accepted",
          only == {"only": "ws://127.0.0.1:1"}, only)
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


def _check_endpoint_negatives():
    invalid_raw = [
        ",a=ws://127.0.0.1:1", "a=ws://127.0.0.1:1,", "a", "=ws://127.0.0.1:1",
        "a=", "a=ws://127.0.0.1:1,a=ws://127.0.0.1:2", "bad name=ws://127.0.0.1:1",
        "a=ws://127.0.0.1:0", "a=ws://127.0.0.1:65536", "a=ws://127.0.0.1",
    ]
    bad_codes = {
        raw: _error_code(lambda r=raw: parse_live_endpoints(r))
        for raw in invalid_raw
    }
    check(
        "13 live endpoint env syntax negatives",
        all(code == "invalid_argument" for code in bad_codes.values()),
        bad_codes,
    )
    denied_raw = [
        "a=ws://localhost:8765", "a=ws://127.0.0.2:8765",
        "a=ws://0.0.0.0:8765", "a=ws://[::ffff:127.0.0.1]:8765",
        "a=http://127.0.0.1:8765", "a=wss://127.0.0.1:8765",
        "a=ws://user:pass@127.0.0.1:8765", "a=ws://127.0.0.1:8765/path",
        "a=ws://127.0.0.1:8765?x=1",
    ]
    denied_codes = {
        raw: _error_code(lambda r=raw: parse_live_endpoints(r))
        for raw in denied_raw
    }
    check(
        "13 live endpoint env non-loopback denied",
        all(code == "access_denied" for code in denied_codes.values()),
        denied_codes,
    )


def check_live_endpoint_parsing():
    _check_endpoint_maps()
    _check_endpoint_negatives()


def _check_list_live(bridge):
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


def _check_read_live(bridge):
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


def _check_read_invalid_args(bridge):
    unknown = _error_code(lambda: read_live_data(
        ["/no/such"], endpoint=bridge.url, duration_ms=200, limit=1
    ))
    check("13 read_live unknown topic invalid",
          unknown == "invalid_argument", unknown)
    calls = (
        (lambda: read_live_data([], endpoint=bridge.url), "empty topics"),
        (lambda: read_live_data(
            ["/diag/system", "/diag/system"], endpoint=bridge.url
        ), "duplicate topics"),
        (lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=0
        ), "duration zero"),
        (lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, limit=0
        ), "limit zero"),
        (lambda: read_live_data(
            ["/diag/system"], endpoint=bridge.url, min_level="loud"
        ), "bad min_level"),
    )
    for call, label in calls:
        code = _error_code(call)
        check(f"13 read_live invalid arg {label}",
              code == "invalid_argument", code)


def check_live_mock_bridge():
    bridge = MockBridge(messages=[
        ("/diag/log", 1000, {"level": 3, "message": "hello"}),
        ("/diag/system", 2000, {"ts_wall": 1.5}),
    ])
    try:
        _check_list_live(bridge)
        _check_read_live(bridge)
        _check_read_invalid_args(bridge)
    finally:
        bridge.stop()
    check("13 mock bridge no unexpected script errors",
          bridge.errors == [], bridge.errors)


def _check_min_level_filter():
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
            endpoint=bridge.url, duration_ms=150, limit=20, min_level="warn",
        )
        log_levels = [
            m["payload"].get("level")
            for m in result["messages"] if m["topic"] == "/diag/log"
        ]
        has_system = any(
            m["topic"] == "/diag/system" for m in result["messages"]
        )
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


def _check_oversize_skip():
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


def _sized_message(log_time, nbytes):
    base = {
        "channel_id": 2, "topic": "/diag/system",
        "log_time_ns": log_time, "payload": {"pad": ""},
    }
    pad_len = nbytes - _message_json_size(base)
    return {"pad": "x" * pad_len}


def _check_message_boundary():
    exact_payload = _sized_message(10, MAX_LIVE_MESSAGE_BYTES)
    too_big_payload = _sized_message(11, MAX_LIVE_MESSAGE_BYTES + 1)
    check(
        "13 sized_message helper exact boundary",
        _message_json_size({
            "channel_id": 2, "topic": "/diag/system",
            "log_time_ns": 10, "payload": exact_payload,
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


def _check_total_cap():
    cap_payload = _sized_message(20, MAX_LIVE_MESSAGE_BYTES)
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


def _check_limit_priority():
    bridge = MockBridge(messages=[("/diag/system", 30, {"ts_wall": 30})])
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


def check_live_filters_and_bounds():
    _check_min_level_filter()
    _check_oversize_skip()
    _check_message_boundary()
    _check_total_cap()
    _check_limit_priority()
