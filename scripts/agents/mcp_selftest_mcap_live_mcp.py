"""MCP JSON-RPC, server-profile and resource-cleanup live selftests."""

import json
import os
import time

import jsonschema

from mcp_mcap_common import LIVE_ENDPOINTS_ENV
from mcp_mcap_live import list_live_channels_data, read_live_data
from mcp_selftest_mcap_live_bridge import (
    MockBridge,
    _client_with_env,
    _error_code,
    _free_port,
    server_profile_channels,
)
from mcp_selftest_mcap_support import check


def _schema_valid(listed, messages):
    by_topic = {c["topic"]: c for c in listed["channels"]}
    for message in messages:
        try:
            jsonschema.validate(
                message["payload"],
                json.loads(by_topic[message["topic"]]["schema"]),
            )
        except Exception:
            return False
    return True


def _check_server_default():
    bridge = MockBridge(
        channels=server_profile_channels(False),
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
        check(
            "15 server profile default 7 channels + schema validation",
            len(listed["channels"]) == 7
            and topics == {"/diag/log", "/diag/system", "/diag/gpu",
                           "/diag/process", "/diag/event", "/diag/rooms",
                           "/diag/sfu"}
            and len(result["messages"]) == 2
            and _schema_valid(listed, result["messages"]),
            (topics, result),
        )
        missing = _error_code(lambda: read_live_data(
            ["/diag/audit"], endpoint=bridge.url, duration_ms=150, limit=1
        ))
        check(
            "15 server non-opted-in sensitive channel hidden",
            missing == "invalid_argument", missing,
        )
    finally:
        bridge.stop()
    check("15 server default mock errors", bridge.errors == [], bridge.errors)


def _check_server_optin():
    bridge = MockBridge(
        channels=server_profile_channels(True),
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
        check(
            "15 server opt-in audit/cred/room replay + dynamic channel",
            len(listed["channels"]) == 10
            and {"/diag/audit", "/diag/cred", "/diag/room/r1"} <= set(by_topic)
            and len(result["messages"]) == 2
            and _schema_valid(listed, result["messages"]),
            (list(by_topic), result),
        )
    finally:
        bridge.stop()
    check("15 server opt-in mock errors", bridge.errors == [], bridge.errors)


def check_live_server_profile():
    _check_server_default()
    _check_server_optin()


def _check_mcp_basic(ctx, bridge):
    client = _client_with_env(ctx, {LIVE_ENDPOINTS_ENV: f"only={bridge.url}"})
    listed = client.tool_json("list_live_channels")
    check(
        "14 MCP list_live_channels default endpoint",
        listed.get("endpoint") == bridge.url
        and len(listed.get("channels", [])) == 3,
        listed,
    )
    response = client.call_tool("read_live", {
        "topics": ["/diag/system"], "duration_ms": 400, "limit": 1,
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
    return client


def _check_mcp_errors(ctx):
    no_env = _client_with_env(ctx, {})
    resp = no_env.call_tool("list_live_channels", {})
    check(
        "14 MCP no live endpoint config isError invalid_argument",
        no_env.tool_error_code(resp) == "invalid_argument",
        no_env.tool_result_text(resp),
    )


def _check_mcp_args(client):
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


def _check_multi_endpoint(ctx, bridge_a, bridge_b, down_port):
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
    denied = client.call_tool("list_live_channels", {
        "endpoint": "ws://localhost:8765",
    })
    check(
        "14 MCP direct non-loopback URL denied",
        client.tool_error_code(denied) == "access_denied",
        client.tool_result_text(denied),
    )


def check_live_mcp_and_multi_endpoint(ctx):
    _check_mcp_errors(ctx)
    bridge = MockBridge(messages=[
        ("/diag/log", 500, {"level": 3, "message": "live warn"}),
        ("/diag/system", 501, {"ts_wall": 5}),
    ])
    try:
        client = _check_mcp_basic(ctx, bridge)
        _check_mcp_args(client)
    finally:
        bridge.stop()
    check("14 primary mock bridge script errors", bridge.errors == [], bridge.errors)

    bridge_a = MockBridge(messages=[("/diag/system", 600, {"ts_wall": 6})])
    bridge_b = MockBridge(messages=[("/diag/system", 601, {"ts_wall": 7})])
    try:
        _check_multi_endpoint(ctx, bridge_a, bridge_b, _free_port())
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
        start_fds = (
            len(os.listdir("/proc/self/fd"))
            if os.path.isdir("/proc/self/fd") else None
        )
        for _ in range(10):
            list_live_channels_data(bridge.url, _timeout=0.5)
            read_live_data(
                ["/diag/system"], endpoint=bridge.url, duration_ms=150, limit=1
            )
        deadline = time.time() + 2.0
        while time.time() < deadline and bridge.active > 0:
            time.sleep(0.02)
        end_fds = (
            len(os.listdir("/proc/self/fd"))
            if os.path.isdir("/proc/self/fd") else None
        )
        fd_ok = start_fds is None or end_fds is None or end_fds <= start_fds + 2
        check(
            "14 repeated calls close sockets and do not leak fds",
            bridge.active == 0 and fd_ok and bridge.errors == [],
            (bridge.active, start_fds, end_fds, bridge.errors),
        )
    finally:
        bridge.stop()
