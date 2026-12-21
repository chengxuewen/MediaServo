"""Read-face selftest cases for local-mcap."""

import json
from pathlib import Path

from mcp_selftest_mcap_support import FIXTURES, ROOT, check



def check_protocol(ctx):
    client = ctx.client
    read_root = ctx.read_root
    # --- tools/list & protocol errors ---
    listed = client.request("tools/list", {})["result"]["tools"]
    names = [tool["name"] for tool in listed]
    expected_tools = {
        "list_roots", "list_slices", "describe_slice",
        "read_messages", "write_slice", "verify_slice",
        "list_live_channels", "read_live",
    }
    check("1 tools/list 8 tools", set(names) == expected_tools and len(names) == 8, names)
    by_name = {tool["name"]: tool for tool in listed}
    read_live_schema = by_name["read_live"]["inputSchema"]
    check(
        "1 tool input schemas",
        set(by_name["describe_slice"]["inputSchema"].get("properties", {})) == {"path"}
        and set(by_name["verify_slice"]["inputSchema"].get("properties", {})) == {"path"}
        and set(by_name["read_messages"]["inputSchema"].get("properties", {}))
        == {"path", "topics", "start_time_ns", "end_time_ns", "limit"}
        and set(by_name["write_slice"]["inputSchema"].get("properties", {}))
        == {"path", "channels", "messages", "options"}
        and set(by_name["list_live_channels"]["inputSchema"].get("properties", {}))
        == {"endpoint"}
        and set(read_live_schema.get("properties", {}))
        == {"topics", "endpoint", "duration_ms", "limit", "min_level"}
        and "topics" in read_live_schema.get("required", [])
        and "properties" in by_name["list_roots"]["inputSchema"]
        and "properties" in by_name["list_slices"]["inputSchema"],
        "schema mismatch",
    )
    unknown = client.request("tools/call", {"name": "no-such-tool", "arguments": {}})
    check("1 unknown tool protocol error", "error" in unknown
          and unknown["error"].get("code") == -32602, unknown)
    unknown_method = client.request("no/such/method", {})
    check("1 unknown method protocol error", "error" in unknown_method, unknown_method)
    missing_arg = client.call_tool("describe_slice", {})
    check(
        "1 missing required arg isError no traceback",
        (missing_arg.get("result") or {}).get("isError") is True
        and "Traceback" not in client.tool_result_text(missing_arg),
        missing_arg,
    )
    bad_limit = client.call_tool("read_messages", {
        "path": str(read_root / "data-2ch.mcap"),
        "limit": 0,
    })
    check("1 limit range isError JSON", client.tool_error_code(bad_limit) == "invalid_argument",
          client.tool_result_text(bad_limit))


def check_list_roots_slices(ctx):
    client = ctx.client
    read_root = ctx.read_root
    write_root = ctx.write_root
    # --- list_roots / list_slices ---
    roots = client.tool_json("list_roots")
    read_paths = {entry["path"]: entry["source"] for entry in roots.get("read_roots", [])}
    write_paths = {entry["path"]: entry["source"] for entry in roots.get("write_roots", [])}
    check(
        "2 list_roots read/write sources",
        read_paths.get(str(ROOT / "run" / "diag")) == "default"
        and read_paths.get(str(FIXTURES)) == "env"
        and read_paths.get(str(read_root)) == "env"
        and write_paths.get(str(write_root)) == "env",
        roots,
    )
    slices_doc = client.tool_json("list_slices")
    roots_by_path = {entry["root"]: entry for entry in slices_doc.get("roots", [])}
    read_entry = roots_by_path.get(str(read_root), {})
    slices = {Path(item["path"]).name: item for item in read_entry.get("slices", [])}
    skipped_paths = {Path(item["path"]).name for item in read_entry.get("skipped", [])}
    check(
        "2 list_slices sealed fixtures listed",
        {"data-2ch.mcap", "log-5ch-zero.mcap", "recovered.mcap", "no-summary.mcap",
         "many-250.mcap", "medium.mcap"} <= set(slices),
        sorted(slices),
    )
    check(
        "2 list_slices times/size golden",
        slices.get("data-2ch.mcap", {}).get("size_bytes") == 47008
        and slices.get("data-2ch.mcap", {}).get("start_time_ns") == 1796891579743508442
        and slices.get("data-2ch.mcap", {}).get("end_time_ns") == 1796891638968902810
        and slices.get("log-5ch-zero.mcap", {}).get("size_bytes") == 820,
        slices.get("data-2ch.mcap"),
    )
    check(
        "2 list_slices no-summary times null",
        slices.get("no-summary.mcap", {}).get("start_time_ns") is None
        and slices.get("no-summary.mcap", {}).get("end_time_ns") is None,
        slices.get("no-summary.mcap"),
    )
    check(
        "2 list_slices skips forbidden/symlink",
        {"x.mcap.tmp", "x.mcap.lock", "y.mcap.recovering.tmp",
         "symlink-out.mcap", "symlink-in.mcap"} <= skipped_paths
        and not ({"x.mcap.tmp", "x.mcap.lock", "y.mcap.recovering.tmp",
                  "symlink-out.mcap", "symlink-in.mcap"} & set(slices)),
        sorted(skipped_paths),
    )
    all_slice_paths = {
        item["path"]
        for root_entry in slices_doc.get("roots", [])
        for item in root_entry.get("slices", [])
    }
    check(
        "2 list_slices quarantine/outside hidden",
        not any("quarantine" in path or "read-evil" in path or "outside" in path
                for path in all_slice_paths),
        "leak",
    )
    check(
        "2 list_slices write root entry",
        str(write_root) in roots_by_path and roots_by_path[str(write_root)].get("slices") == [],
        sorted(roots_by_path),
    )


def check_describe(ctx):
    client = ctx.client
    read_root = ctx.read_root
    # --- describe_slice ---
    data_path = str(read_root / "data-2ch.mcap")
    described = client.tool_json("describe_slice", {"path": data_path})
    check(
        "3 describe 2-channel golden",
        described.get("channels") == [
            {"id": 1, "topic": "/diag/system", "message_encoding": "application/json"},
            {"id": 2, "topic": "/diag/gpu", "message_encoding": "application/json"},
        ]
        and described.get("message_count") == 116
        and described.get("channel_message_counts") == {"1": 58, "2": 58}
        and described.get("start_time_ns") == 1796891579743508442
        and described.get("end_time_ns") == 1796891638968902810
        and "has_summary" not in described,
        described,
    )
    log_path = str(read_root / "log-5ch-zero.mcap")
    log_desc = client.tool_json("describe_slice", {"path": log_path})
    log_topics = [channel["topic"] for channel in log_desc.get("channels", [])]
    check(
        "3 describe 5-channel zero-message golden",
        len(log_desc.get("channels", [])) == 5
        and log_desc.get("message_count") == 0
        and log_desc.get("channel_message_counts") == {str(i): 0 for i in range(1, 6)}
        and log_topics[0] == "/diag/log//agent"
        and log_topics[-1] == "/diag/log//audio",
        log_desc,
    )
    recovered_desc = client.tool_json(
        "describe_slice", {"path": str(read_root / "recovered.mcap")}
    )
    check(
        "3 describe recovered sample",
        recovered_desc.get("message_count") == 84
        and recovered_desc.get("channel_message_counts") == {"1": 42, "2": 42},
        recovered_desc,
    )
    no_summary_desc = client.call_tool(
        "describe_slice", {"path": str(read_root / "no-summary.mcap")}
    )
    check(
        "3 describe no-summary isError read_failed",
        client.tool_error_code(no_summary_desc) == "read_failed",
        client.tool_result_text(no_summary_desc),
    )
    for bad_name in ("truncated.mcap", "missing-footer.mcap", "bad-magic.mcap"):
        response = client.call_tool("describe_slice", {"path": str(read_root / bad_name)})
        check(
            f"3 describe {bad_name} isError read_failed",
            client.tool_error_code(response) == "read_failed"
            and "Traceback" not in client.tool_result_text(response),
            client.tool_result_text(response),
        )


def check_read_messages(ctx):
    check_read_basic(ctx)
    check_read_windows(ctx)
    check_read_errors(ctx)


def check_read_basic(ctx):
    client = ctx.client
    read_root = ctx.read_root
    data_path = str(read_root / "data-2ch.mcap")
    log_path = str(read_root / "log-5ch-zero.mcap")
    # --- read_messages ---
    ndjson = client.tool_text("read_messages", {"path": data_path})
    lines = [line for line in ndjson.splitlines() if line]
    first_obj = json.loads(lines[0]) if lines else None
    first_keys = [item[0] for item in json.loads(lines[0], object_pairs_hook=list)] if lines else []
    check(
        "4 read_messages 2-channel golden",
        len(lines) == 116
        and first_keys == [
            "channel_id", "topic", "log_time_ns", "publish_time_ns", "sequence", "payload",
        ]
        and first_obj.get("channel_id") == 1
        and first_obj.get("topic") == "/diag/system"
        and first_obj.get("log_time_ns") == 1796891579743508442
        and isinstance(first_obj.get("payload"), dict),
        f"lines={len(lines)} keys={first_keys}",
    )
    system_text = client.tool_text("read_messages", {"path": data_path, "topics": "/diag/system"})
    gpu_text = client.tool_text("read_messages", {"path": data_path, "topics": ["/diag/gpu"]})
    unknown_topic = client.tool_text("read_messages", {"path": data_path, "topics": "/nope"})
    check(
        "4 read_messages topic filters/empty",
        len(system_text.splitlines()) == 58
        and all(json.loads(line)["topic"] == "/diag/system"
                for line in system_text.splitlines())
        and len(gpu_text.splitlines()) == 58
        and all(json.loads(line)["topic"] == "/diag/gpu"
                for line in gpu_text.splitlines())
        and unknown_topic == "",
        f"system={len(system_text.splitlines())} gpu={len(gpu_text.splitlines())}",
    )
    zero_text = client.tool_text("read_messages", {"path": log_path})
    check("4 read_messages 0-message slice empty", zero_text == "", zero_text)


def check_read_windows(ctx):
    client = ctx.client
    read_root = ctx.read_root
    many_path = str(read_root / "many-250.mcap")
    many_path = str(read_root / "many-250.mcap")
    default_many = client.tool_text("read_messages", {"path": many_path}).splitlines()
    max_many = client.tool_text("read_messages", {"path": many_path, "limit": 5000}).splitlines()
    one_many = client.tool_text("read_messages", {"path": many_path, "limit": 1}).splitlines()
    check(
        "4 read_messages limit default/max/early-stop",
        len(default_many) == 200 and len(max_many) == 250 and len(one_many) == 1,
        f"{len(default_many)}/{len(max_many)}/{len(one_many)}",
    )
    empty_window = client.tool_text("read_messages", {
        "path": many_path, "start_time_ns": 1000, "end_time_ns": 1000,
    })
    half_open = client.tool_text("read_messages", {
        "path": many_path, "start_time_ns": 1000, "end_time_ns": 1010,
    }).splitlines()
    start_only = client.tool_text("read_messages", {
        "path": many_path, "start_time_ns": 1010, "limit": 5000,
    }).splitlines()
    end_only = client.tool_text("read_messages", {
        "path": many_path, "end_time_ns": 1010,
    }).splitlines()
    check(
        "4 read_messages half-open window boundaries",
        empty_window == "" and len(half_open) == 1
        and json.loads(half_open[0])["log_time_ns"] == 1000
        and len(start_only) == 249 and len(end_only) == 1,
        f"empty={empty_window!r} half={len(half_open)} start={len(start_only)} end={len(end_only)}",
    )


def check_read_errors(ctx):
    client = ctx.client
    read_root = ctx.read_root
    many_path = str(read_root / "many-250.mcap")
    data_path = str(read_root / "data-2ch.mcap")
    reverse_window = client.call_tool("read_messages", {
        "path": many_path, "start_time_ns": 20, "end_time_ns": 10,
    })
    check("4 read_messages start>end invalid", client.tool_error_code(reverse_window)
          == "invalid_argument", client.tool_result_text(reverse_window))
    for bad_limit_value in (0, -1, 5001):
        response = client.call_tool("read_messages", {
            "path": data_path, "limit": bad_limit_value,
        })
        check(f"4 read_messages invalid limit {bad_limit_value}",
              client.tool_error_code(response) == "invalid_argument",
              client.tool_result_text(response))
    wrong_type_limit = client.call_tool("read_messages", {
        "path": data_path, "limit": 1.5,
    })
    check(
        "4 read_messages wrong-type limit isError no traceback",
        (wrong_type_limit.get("result") or {}).get("isError") is True
        and "Traceback" not in client.tool_result_text(wrong_type_limit),
        client.tool_result_text(wrong_type_limit),
    )
    for bad_name, want_code in (
        ("bad-json.mcap", "payload_decode_error"),
        ("bad-utf8.mcap", "payload_decode_error"),
        ("non-json-enc.mcap", "payload_decode_error"),
        ("truncated.mcap", "read_failed"),
        ("missing-footer.mcap", "read_failed"),
        ("crc-bad.mcap", "read_failed"),
        ("bad-magic.mcap", "read_failed"),
    ):
        response = client.call_tool("read_messages", {"path": str(read_root / bad_name)})
        check(
            f"4 read_messages {bad_name} -> {want_code} no traceback",
            client.tool_error_code(response) == want_code
            and "Traceback" not in client.tool_result_text(response),
            client.tool_result_text(response),
        )

def check_read_face(ctx):
    check_protocol(ctx)
    check_list_roots_slices(ctx)
    check_describe(ctx)
    check_read_messages(ctx)


def check_read_boundaries(ctx):
    client = ctx.client
    read_root = ctx.read_root
    outside = ctx.outside
    tmp = ctx.tmp
    # --- path boundary across all read tools ---
    bad_read_paths = [
        ("outside absolute", "/etc/passwd", "access_denied", "/etc/passwd"),
        ("tmp artifact", str(read_root / "x.mcap.tmp"), "access_denied", "x.mcap.tmp"),
        ("lock artifact", str(read_root / "x.mcap.lock"), "access_denied", "x.mcap.lock"),
        ("recovering artifact", str(read_root / "y.mcap.recovering.tmp"),
         "access_denied", "y.mcap.recovering.tmp"),
        ("prefix scam", str(tmp / "read-evil" / "evil.mcap"), "access_denied",
         str(tmp / "read-evil" / "evil.mcap")),
        ("outside root", str(outside / "evil.mcap"), "access_denied",
         str(outside / "evil.mcap")),
        ("symlink out", str(read_root / "symlink-out.mcap"), "access_denied",
         str(read_root / "symlink-out.mcap")),
        ("symlink in", str(read_root / "symlink-in.mcap"), "access_denied",
         str(read_root / "symlink-in.mcap")),
        ("parent symlink", str(read_root / "parent-link" / "data-2ch.mcap"),
         "access_denied", str(read_root / "parent-link" / "data-2ch.mcap")),
    ]
    for label, bad_path, expected_code, request_text in bad_read_paths:
        for tool_name in ("describe_slice", "read_messages", "verify_slice"):
            response = client.call_tool(tool_name, {"path": bad_path})
            text = client.tool_result_text(response)
            check(
                f"8 {tool_name} {label} -> {expected_code}",
                client.tool_error_code(response) == expected_code
                and request_text in text
                and "MEDIASERVO_MCAP_ROOTS" in text
                and "Traceback" not in text
                and (label != "symlink out" or str(outside / "evil.mcap") not in text),
                text,
            )
    missing_response = client.call_tool(
        "read_messages", {"path": str(read_root / "missing.mcap")}
    )
    check(
        "8 missing file inside root not_found",
        client.tool_error_code(missing_response) == "not_found",
        client.tool_result_text(missing_response),
    )
