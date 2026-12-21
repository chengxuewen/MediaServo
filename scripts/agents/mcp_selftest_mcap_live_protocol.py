"""Protocol robustness selftests for local-mcap live bridge reads."""

import json
import struct

from foxglove_ws import MAX_FRAME_BYTES
from mcp_mcap_live import list_live_channels_data, read_live_data
from mcp_selftest_mcap_live_bridge import (
    MockBridge,
    _error_code,
    _frame,
    _free_port,
    _handshake,
    default_channels,
)
from mcp_selftest_mcap_support import check


def _expect_code(label, fn, expected):
    code = _error_code(fn)
    check(label, code == expected, code)
    return code


def _check_list_failure(label, mode, expected="read_failed", timeout=0.5):
    bridge = MockBridge(**mode)
    try:
        _expect_code(label, lambda: list_live_channels_data(
            bridge.url, _timeout=timeout
        ), expected)
    finally:
        bridge.stop()


def _check_handshake_failures():
    modes = ("bad_status", "bad_accept", "no_subprotocol", "bad_upgrade", "close_mid")
    for mode in modes:
        _check_list_failure(
            f"13 handshake {mode} maps read_failed",
            {"handshake_mode": mode},
            timeout=0.3,
        )


def _check_advertise_failures():
    for mode in ("bad_json", "duplicate", "oversize", "oversize_schema"):
        _check_list_failure(
            f"13 advertise {mode} maps read_failed",
            {"advertise_mode": mode},
        )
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
    bridge = MockBridge(channels=[dict(default_channels()[0], schema="\ud800")])
    try:
        _expect_code(
            "13 surrogate advertise schema maps read_failed",
            lambda: list_live_channels_data(bridge.url, _timeout=0.5),
            "read_failed",
        )
    finally:
        bridge.stop()
    _check_list_failure(
        "13 advertise timeout maps read_failed",
        {"advertise_mode": "silent"},
        timeout=0.2,
    )
    closed_port = _free_port()
    _expect_code(
        "13 connection refused maps read_failed",
        lambda: list_live_channels_data(
            f"ws://127.0.0.1:{closed_port}", _timeout=0.3
        ),
        "read_failed",
    )


def _check_message_frame_modes():
    cases = [
        (
            "13 fragmented messageData reassembled",
            {"messages": [("/diag/system", 100, {"ts_wall": 1})],
             "fragment_messages": True},
            lambda result: len(result["messages"]) == 1
            and result["messages"][0]["log_time_ns"] == 100,
        ),
        (
            "13 coalesced frames both decoded",
            {"messages": [("/diag/system", 101, {"ts_wall": 1}),
                          ("/diag/system", 102, {"ts_wall": 2})],
             "coalesce_messages": True},
            lambda result: [
                m["log_time_ns"] for m in result["messages"]
            ] == [101, 102],
        ),
    ]
    for label, kwargs, predicate in cases:
        bridge = MockBridge(**kwargs)
        try:
            result = read_live_data(
                ["/diag/system"], endpoint=bridge.url,
                duration_ms=300, limit=2,
            )
            check(label, predicate(result), result)
        finally:
            bridge.stop()


def _check_fragmented_advertise_and_ping():
    bridge = MockBridge(
        messages=[("/diag/system", 103, {"ts_wall": 3})],
        advertise_mode="fragmented",
    )
    try:
        listed = list_live_channels_data(bridge.url, _timeout=0.5)
        check("13 fragmented advertise with interleaved ping",
              len(listed["channels"]) == 3, listed)
    finally:
        bridge.stop()
    bridge = MockBridge(
        messages=[("/diag/system", 104, {"ts_wall": 4})],
        ping_before_messages=True,
    )
    try:
        result = read_live_data(
            ["/diag/system"], endpoint=bridge.url, duration_ms=300, limit=1
        )
        check(
            "13 ping answered with pong before messages",
            len(result["messages"]) == 1 and bridge.got_pong == b"ping-test",
            (result, bridge.got_pong),
        )
    finally:
        bridge.stop()


def _check_frame_modes():
    _check_message_frame_modes()
    _check_fragmented_advertise_and_ping()


def _custom_script(actions):
    def script(bridge, conn):
        if _handshake(conn) != "ok":
            return
        bridge.send_advertise(conn)
        sub = bridge.read_subscribe(conn, timeout=0.6)
        if sub is not None:
            actions(bridge, conn, sub)
    return script


def _message_script(build_body):
    def actions(_bridge, conn, sub):
        sub_id = sub["subscriptions"][0]["id"]
        frame = (
            bytes([1]) + struct.pack("<I", sub_id) + struct.pack("<Q", 1)
            + build_body(sub_id)
        )
        conn.sendall(_frame(2, frame))
    return actions


def _raw_frame_script(build_payload):
    def actions(_bridge, conn, _sub):
        payload = build_payload(conn)
        if payload is not None:
            conn.sendall(payload)
    return actions


def _check_malformed_frames():
    script_cases = [
        ("13 short messageData maps read_failed",
         _raw_frame_script(lambda _conn: _frame(2, b"\x01\x00")), "read_failed"),
        ("13 bad messageData opcode maps read_failed",
         _raw_frame_script(lambda _conn: _frame(
             2, b"\x02" + struct.pack("<I", 1) + struct.pack("<Q", 1)
         )), "read_failed"),
        ("13 invalid JSON payload maps payload_decode_error",
         _message_script(lambda _sid: b"not-json"), "payload_decode_error"),
        ("13 invalid UTF-8 payload maps payload_decode_error",
         _message_script(lambda _sid: b"\xff\xfe"), "payload_decode_error"),
        ("13 surrogate JSON payload maps payload_decode_error",
         _message_script(
             lambda _sid: json.dumps({"message": "\ud800"}).encode("ascii")
         ), "payload_decode_error"),
        ("13 close after subscribe maps read_failed",
         _raw_frame_script(lambda conn: conn.close()), "read_failed"),
        ("13 illegal opcode maps read_failed",
         _raw_frame_script(lambda _conn: _frame(0x3, b"bad")), "read_failed"),
        ("13 oversized frame maps read_failed",
         _raw_frame_script(lambda _conn: (
             bytes([0x82, 127]) + struct.pack(">Q", MAX_FRAME_BYTES + 1)
         )), "read_failed"),
    ]
    for label, actions, expected in script_cases:
        bridge = MockBridge(script=_custom_script(actions))
        try:
            _expect_code(
                label,
                lambda: read_live_data(
                    ["/diag/system"], endpoint=bridge.url,
                    duration_ms=300, limit=1,
                ),
                expected,
            )
        finally:
            bridge.stop()


def check_live_protocol_robustness():
    _check_handshake_failures()
    _check_advertise_failures()
    _check_frame_modes()
    _check_malformed_frames()
