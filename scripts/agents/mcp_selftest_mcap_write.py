"""Write / verify selftest cases for local-mcap."""

import hashlib
import json
import os
from pathlib import Path

from mcap.reader import SeekingReader

from mcp_selftest_mcap_support import (
    FIXTURES,
    ROOT,
    SPARSE_CHANNELS,
    SPARSE_MESSAGES,
    McpClient,
    check,
)



def check_write_roundtrip(ctx):
    client = ctx.client
    write_root = ctx.write_root
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    written_path = str(write_root / "written.mcap")
    write_result = client.tool_json("write_slice", {
        "path": written_path,
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    written_file = Path(written_path)
    actual_sha = hashlib.sha256(written_file.read_bytes()).hexdigest()
    check(
        "5 write_slice result contract",
        list(write_result.keys()) == [
            "path", "size_bytes", "sha256", "channel_count", "message_count",
            "start_time_ns", "end_time_ns", "compression", "chunk_size_bytes",
            "crc_enabled",
        ]
        and write_result["path"] == written_path
        and write_result["size_bytes"] == written_file.stat().st_size
        and write_result["sha256"] == actual_sha
        and write_result["channel_count"] == 2
        and write_result["message_count"] == 2
        and write_result["start_time_ns"] == 1000
        and write_result["end_time_ns"] == 2500
        and write_result["compression"] == "lz4"
        and write_result["chunk_size_bytes"] == 262144
        and write_result["crc_enabled"] is True,
        write_result,
    )
    with open(written_file, "rb") as handle:
        summary = SeekingReader(handle, validate_crcs=True).get_summary()
    check(
        "5 write_slice no schema and requested ids",
        summary is not None and len(summary.schemas) == 0
        and sorted(summary.channels) == [7, 9]
        and all(channel.schema_id == 0 for channel in summary.channels.values())
        and all(channel.message_encoding == "json" for channel in summary.channels.values()),
        "summary mismatch",
    )


def check_write_legacy_alias(ctx):
    client = ctx.client
    legacy_path = str(ctx.write_root / "legacy-alias.mcap")
    client.tool_json("write_slice", {
        "path": legacy_path,
        "channels": [{"id": 1, "topic": "/legacy", "message_encoding": "application/json"}],
        "messages": [{"channel_id": 1, "log_time_ns": 1, "payload": {"ok": True}}],
    })
    legacy_desc = client.tool_json("describe_slice", {"path": legacy_path})
    check(
        "5 write_slice legacy application/json alias normalized to json",
        legacy_desc.get("channels") == [
            {"id": 1, "topic": "/legacy", "message_encoding": "json"},
        ],
        legacy_desc,
    )


def check_write_readback(ctx):
    client = ctx.client
    write_root = ctx.write_root
    sparse_channels = SPARSE_CHANNELS
    written_path = str(write_root / "written.mcap")
    written_desc = client.tool_json("describe_slice", {"path": written_path})
    check(
        "5 write_slice describe round-trip",
        written_desc.get("channels") == sparse_channels
        and written_desc.get("message_count") == 2
        and written_desc.get("channel_message_counts") == {"7": 1, "9": 1},
        written_desc,
    )
    written_lines = client.tool_text("read_messages", {"path": written_path}).splitlines()
    parsed_lines = [json.loads(line) for line in written_lines]
    check(
        "5 write_slice Python read round-trip",
        len(parsed_lines) == 2
        and parsed_lines[0]["channel_id"] == 7
        and parsed_lines[0]["sequence"] == 1
        and parsed_lines[0]["payload"] == {"value": 1, "label": "first"}
        and parsed_lines[1]["channel_id"] == 9
        and parsed_lines[1]["publish_time_ns"] == 2600
        and parsed_lines[1]["sequence"] == 0
        and parsed_lines[1]["payload"] == {"value": 2},
        parsed_lines,
    )
    written_verify = client.tool_json("verify_slice", {"path": written_path})
    check(
        "5 write_slice verify round-trip",
        written_verify.get("ok") is True and written_verify.get("lossy") is False
        and written_verify.get("has_header") is True
        and written_verify.get("has_footer") is True
        and written_verify.get("has_summary") is True
        and written_verify.get("has_data_end") is True
        and written_verify.get("channels") == sparse_channels
        and written_verify.get("message_count") == 2
        and written_verify.get("channel_message_counts") == {"7": 1, "9": 1}
        and written_verify.get("start_time_ns") == 1000
        and written_verify.get("end_time_ns") == 2500
        and written_verify.get("errors") == []
        and written_verify.get("warnings") == [],
        written_verify,
    )


def check_write_zero_and_compressions(ctx):
    client = ctx.client
    write_root = ctx.write_root
    zero_path = str(write_root / "zero.mcap")
    zero_write = client.tool_json("write_slice", {
        "path": zero_path,
        "channels": [{"id": 1, "topic": "/zero", "message_encoding": "json"}],
        "messages": [],
    })
    zero_verify = client.tool_json("verify_slice", {"path": zero_path})
    zero_desc = client.tool_json("describe_slice", {"path": zero_path})
    check(
        "5 write_slice zero-message slice",
        zero_write.get("message_count") == 0
        and zero_write.get("start_time_ns") is None
        and zero_write.get("end_time_ns") is None
        and zero_verify.get("ok") is True
        and zero_verify.get("message_count") == 0
        and zero_verify.get("channel_message_counts") == {"1": 0}
        and zero_verify.get("start_time_ns") is None
        and zero_verify.get("end_time_ns") is None
        and zero_desc.get("message_count") == 0
        and zero_desc.get("channel_message_counts") == {"1": 0},
        (zero_write, zero_verify, zero_desc),
    )
    for compression in ("zstd", "none"):
        comp_path = str(write_root / f"comp-{compression}.mcap")
        comp_write = client.tool_json("write_slice", {
            "path": comp_path,
            "channels": [{"id": 1, "topic": "/comp", "message_encoding": "json"}],
            "messages": [{"channel_id": 1, "log_time_ns": 42, "payload": {"comp": compression}}],
            "options": {"compression": compression},
        })
        comp_verify = client.tool_json("verify_slice", {"path": comp_path})
        comp_read = client.tool_text("read_messages", {"path": comp_path}).splitlines()
        check(
            f"5 write_slice compression {compression} round-trip",
            comp_write.get("compression") == compression
            and comp_verify.get("ok") is True
            and len(comp_read) == 1
            and json.loads(comp_read[0])["payload"] == {"comp": compression},
            (comp_write, comp_verify),
        )


def check_write_positive(ctx):
    check_write_roundtrip(ctx)
    check_write_legacy_alias(ctx)
    check_write_readback(ctx)
    check_write_zero_and_compressions(ctx)
    check_write_edges(ctx)


def check_write_edges(ctx):
    check_write_existing_and_outside(ctx)
    check_write_special_targets(ctx)
    check_write_invalid_args(ctx)


def check_write_existing_and_outside(ctx):
    client = ctx.client
    read_root = ctx.read_root
    write_root = ctx.write_root
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    written_path = str(write_root / "written.mcap")
    written_file = Path(written_path)
    original_bytes = written_file.read_bytes()
    duplicate_write = client.call_tool("write_slice", {
        "path": written_path,
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 write_slice existing target already_exists unchanged",
        client.tool_error_code(duplicate_write) == "already_exists"
        and written_file.read_bytes() == original_bytes,
        client.tool_result_text(duplicate_write),
    )
    outside_write = client.call_tool("write_slice", {
        "path": str(read_root / "should-not-write.mcap"),
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 write_slice outside write root access_denied",
        client.tool_error_code(outside_write) == "access_denied"
        and not (read_root / "should-not-write.mcap").exists(),
        client.tool_result_text(outside_write),
    )


def check_write_special_targets(ctx):
    client = ctx.client
    write_root = ctx.write_root
    outside = ctx.outside
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    symlink_target = write_root / "symlink-target.mcap"
    symlink_target.symlink_to(outside / "evil.mcap")
    symlink_parent = write_root / "symlink-parent"
    symlink_parent.symlink_to(outside)
    fifo_path = write_root / "fifo.mcap"
    os.mkfifo(fifo_path)
    special_cases = [
        ("symlink target", symlink_target),
        ("symlink parent", symlink_parent / "new.mcap"),
        ("fifo target", fifo_path),
        ("forbidden tmp", write_root / "bad.mcap.tmp"),
        ("forbidden lock", write_root / "bad.mcap.lock"),
        ("forbidden recovering", write_root / "bad.mcap.recovering.tmp"),
    ]
    for label, target in special_cases:
        response = client.call_tool("write_slice", {
            "path": str(target),
            "channels": sparse_channels,
            "messages": sparse_messages,
        })
        check(
            f"6 write_slice {label} access_denied",
            client.tool_error_code(response) == "access_denied",
            client.tool_result_text(response),
        )
    check(
        "6 write_slice symlink/parent did not write outside",
        not (outside / "new.mcap").exists()
        and (outside / "evil.mcap").read_bytes() == (FIXTURES / "data-2ch.mcap").read_bytes(),
        "outside changed",
    )


def check_write_invalid_args(ctx):
    client = ctx.client
    write_root = ctx.write_root
    invalid_cases = [
        ("empty channels", {"channels": [], "messages": []}),
        ("duplicate channel id", {
            "channels": [
                {"id": 1, "topic": "/a"},
                {"id": 1, "topic": "/b"},
            ],
            "messages": [],
        }),
        ("unknown message channel", {
            "channels": [{"id": 1, "topic": "/a"}],
            "messages": [{"channel_id": 2, "log_time_ns": 1, "payload": {}}],
        }),
        ("non-json encoding", {
            "channels": [{"id": 1, "topic": "/a", "message_encoding": "application/cbor"}],
            "messages": [],
        }),
        ("bad compression", {
            "channels": [{"id": 1, "topic": "/a"}],
            "messages": [],
            "options": {"compression": "gzip"},
        }),
        ("bad chunk size", {
            "channels": [{"id": 1, "topic": "/a"}],
            "messages": [],
            "options": {"chunk_size_bytes": 0},
        }),
    ]
    for label, body in invalid_cases:
        response = client.call_tool("write_slice", {
            "path": str(write_root / "invalid.mcap"),
            **body,
        })
        check(
            f"6 write_slice invalid {label} invalid_argument",
            client.tool_error_code(response) == "invalid_argument"
            and not (write_root / "invalid.mcap").exists(),
            client.tool_result_text(response),
        )



def check_verify_valid(ctx):
    client = ctx.client
    read_root = ctx.read_root
    # --- verify_slice positives/negatives ---
    for name, expected_messages in (
        ("data-2ch.mcap", 116),
        ("log-5ch-zero.mcap", 0),
        ("recovered.mcap", 84),
        ("many-250.mcap", 250),
        ("medium.mcap", 1000),
    ):
        result = client.tool_json("verify_slice", {"path": str(read_root / name)})
        check(
            f"7 verify valid {name}",
            result.get("ok") is True and result.get("lossy") is False
            and result.get("has_header") is True
            and result.get("has_footer") is True
            and result.get("has_data_end") is True
            and result.get("message_count") == expected_messages
            and result.get("errors") == [],
            result,
        )
    no_summary_verify = client.tool_json(
        "verify_slice", {"path": str(read_root / "no-summary.mcap")}
    )
    check(
        "7 verify no-summary valid has_summary=false",
        no_summary_verify.get("ok") is True
        and no_summary_verify.get("lossy") is False
        and no_summary_verify.get("has_summary") is False
        and no_summary_verify.get("has_header") is True
        and no_summary_verify.get("has_footer") is True
        and no_summary_verify.get("message_count") == 1,
        no_summary_verify,
    )
    check_verify_warnings(ctx)


def check_verify_warnings(ctx):
    client = ctx.client
    read_root = ctx.read_root
    warning_cases = [
        ("non-json-enc.mcap", "unsupported_payload_encoding",
         "7 verify non-json encoding warning only"),
        ("data-2ch.mcap", "legacy_json_encoding",
         "7 verify legacy application/json warns Foxglove incompatible"),
        ("log-5ch-zero.mcap", "foxglove_log_schema_missing",
         "7 verify legacy log channels warn missing foxglove.Log schema"),
        ("log-schema-name-bad.mcap", "foxglove_log_schema_mismatch",
         "7 verify log channel warns wrong schema name"),
        ("log-schema-encoding-bad.mcap", "foxglove_log_schema_mismatch",
         "7 verify log channel warns wrong schema encoding"),
    ]
    for name, code, label in warning_cases:
        result = client.tool_json("verify_slice", {"path": str(read_root / name)})
        check(
            label,
            result.get("ok") is True
            and result.get("errors") == []
            and any(w.get("code") == code for w in result.get("warnings", [])),
            result,
        )
    ok_result = client.tool_json(
        "verify_slice", {"path": str(read_root / "log-schema-ok.mcap")}
    )
    check(
        "7 verify valid foxglove.Log schema passes without warning",
        ok_result.get("ok") is True
        and ok_result.get("errors") == []
        and ok_result.get("warnings") == [],
        ok_result,
    )


def check_verify(ctx):
    check_verify_valid(ctx)
    check_verify_errors(ctx)


def check_verify_errors(ctx):
    client = ctx.client
    read_root = ctx.read_root
    mod = ctx.mod
    error_cases = [
        ("truncated.mcap", "truncated_record", True),
        ("missing-footer.mcap", "missing_footer", True),
        ("crc-bad.mcap", "crc_mismatch", False),
        ("bad-json.mcap", "payload_decode_error", False),
        ("bad-utf8.mcap", "payload_decode_error", False),
        ("unknown-compression.mcap", "unsupported_compression", False),
        ("record-too-large.mcap", "record_too_large", False),
        ("bad-magic.mcap", "container_malformed", False),
    ]
    for name, code, want_lossy in error_cases:
        result = client.tool_json("verify_slice", {"path": str(read_root / name)})
        codes = [item.get("code") for item in result.get("errors", [])]
        check(
            f"7 verify {name} -> {code}",
            result.get("ok") is False and code in codes
            and result.get("lossy") is want_lossy,
            result,
        )
    scan_result = mod.verify_slice_data(str(read_root / "data-2ch.mcap"), max_scan_bytes=100)
    check(
        "7 verify scan_limit_exceeded",
        scan_result.get("ok") is False
        and scan_result.get("lossy") is True
        and any(item.get("code") == "scan_limit_exceeded"
                for item in scan_result.get("errors", [])),
        scan_result,
    )

def check_write_roots_configs(ctx):
    sparse_channels = SPARSE_CHANNELS
    sparse_messages = SPARSE_MESSAGES
    read_root = ctx.read_root
    write_root = ctx.write_root
    main_env = ctx.main_env
    extra_clients = ctx.extra_clients
    # --- write roots configurations (separate servers) ---
    no_write_env = dict(main_env)
    no_write_env.pop("MEDIASERVO_MCAP_WRITE_ROOTS", None)
    no_write_client = McpClient(no_write_env)
    extra_clients.append(no_write_client)
    no_write_roots = no_write_client.tool_json("list_roots")
    no_write_response = no_write_client.call_tool("write_slice", {
        "path": str(write_root / "no-root.mcap"),
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 no write root rejects write with hint",
        no_write_roots.get("write_roots") == []
        and no_write_client.tool_error_code(no_write_response) == "access_denied"
        and "MEDIASERVO_MCAP_WRITE_ROOTS" in no_write_client.tool_result_text(no_write_response)
        and not (write_root / "no-root.mcap").exists(),
        no_write_client.tool_result_text(no_write_response),
    )
    overlap_env = dict(main_env)
    overlap_env["MEDIASERVO_MCAP_WRITE_ROOTS"] = str(read_root)
    overlap_client = McpClient(overlap_env)
    extra_clients.append(overlap_client)
    overlap_response = overlap_client.call_tool("write_slice", {
        "path": str(read_root / "overlap.mcap"),
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 write root inside read root rejected",
        overlap_client.tool_error_code(overlap_response) == "access_denied"
        and not (read_root / "overlap.mcap").exists(),
        overlap_client.tool_result_text(overlap_response),
    )
    default_write_env = dict(main_env)
    default_write_env["MEDIASERVO_MCAP_WRITE_ROOTS"] = str(ROOT / "run" / "diag")
    default_write_client = McpClient(default_write_env)
    extra_clients.append(default_write_client)
    default_write_target = ROOT / "run" / "diag" / "mcp-selftest-should-not-exist.mcap"
    default_write_response = default_write_client.call_tool("write_slice", {
        "path": str(default_write_target),
        "channels": sparse_channels,
        "messages": sparse_messages,
    })
    check(
        "6 write root equal default run/diag rejected",
        default_write_client.tool_error_code(default_write_response) == "access_denied"
        and not default_write_target.exists(),
        default_write_client.tool_result_text(default_write_response),
    )
