"""Read / list / write operations for local-mcap."""

import hashlib
import json
import os
import stat
import struct
from pathlib import Path

from mcap.exceptions import EndOfFile, InvalidMagic, McapError
from mcap.reader import SeekingReader
from mcap.records import Channel
from mcap.stream_reader import CRCValidationError
from mcap.writer import CompressionType, IndexType, Writer
from mcp.server.mcpserver.exceptions import ToolError

from mcp_mcap_common import (
    DEFAULT_LIMIT,
    JSON_MESSAGE_ENCODINGS,
    MAX_LIMIT,
    VERIFY_MAX_RECORD_BYTES,
    _is_within,
    _no_symlink_components,
    allowed_read_roots,
    fail,
    invalid,
    validate_int_arg,
    validate_read_path,
    validate_write_target,
)

READ_ERRORS = (
    EndOfFile, InvalidMagic, McapError, CRCValidationError, OSError,
    ValueError, struct.error, KeyError, IndexError,
)


def _summary_times(path: Path) -> tuple[int | None, int | None]:
    try:
        with open(path, "rb") as handle:
            reader = SeekingReader(handle, record_size_limit=VERIFY_MAX_RECORD_BYTES)
            summary = reader.get_summary()
        if summary is None or summary.statistics is None:
            return None, None
        return (
            int(summary.statistics.message_start_time),
            int(summary.statistics.message_end_time),
        )
    except Exception:
        # A sealed .mcap with a missing/corrupt summary is still listed with null times.
        return None, None


def _list_root_slices(root_path: Path, root_resolved: Path) -> dict:
    slices = []
    skipped = []

    def skip(path: Path, reason: str) -> None:
        skipped.append({"path": str(path), "reason": reason})

    try:
        entries = sorted(os.scandir(root_path), key=lambda item: item.name)
    except FileNotFoundError:
        skip(root_path, "root missing")
        return {"root": str(root_path), "slices": slices, "skipped": skipped}
    except OSError as exc:
        skip(root_path, f"root unreadable: {exc}")
        return {"root": str(root_path), "slices": slices, "skipped": skipped}
    for item in entries:
        name = item.name
        full = root_path / name
        if name.endswith(".tmp") or name.endswith(".lock"):
            skip(full, "unsealed/forbidden artifact")
            continue
        if not name.endswith(".mcap"):
            continue
        try:
            info = os.lstat(full)
        except OSError as exc:
            skip(full, f"lstat failed: {exc}")
            continue
        if stat.S_ISLNK(info.st_mode):
            skip(full, "symlink")
            continue
        if not stat.S_ISREG(info.st_mode):
            skip(full, "not a regular file")
            continue
        if not _is_within(full.resolve(), root_resolved) or not _no_symlink_components(
            root_path, Path(name)
        ):
            skip(full, "outside root or symlink component")
            continue
        start_time, end_time = _summary_times(full)
        slices.append({
            "path": str(full),
            "size_bytes": int(info.st_size),
            "start_time_ns": start_time,
            "end_time_ns": end_time,
        })
    return {"root": str(root_path), "slices": slices, "skipped": skipped}


def list_slices_data() -> dict:
    return {
        "roots": [
            _list_root_slices(entry["_abs"], entry["_resolved"])
            for entry in allowed_read_roots()
        ]
    }


def describe_slice_data(path_arg: str) -> dict:
    raw_abs = validate_read_path(path_arg)
    try:
        with open(raw_abs, "rb") as handle:
            reader = SeekingReader(
                handle,
                validate_crcs=True,
                record_size_limit=VERIFY_MAX_RECORD_BYTES,
            )
            summary = reader.get_summary()
    except READ_ERRORS as exc:
        fail("read_failed", f"Cannot read summary for {path_arg}: {exc}", "")
    if summary is None:
        fail("read_failed", f"Slice has no summary: {path_arg}", "")
    stats = summary.statistics
    raw_counts = stats.channel_message_counts if stats is not None else {}
    channels = sorted((summary.channels or {}).values(), key=lambda item: int(item.id))
    channel_list = [
        {
            "id": int(channel.id),
            "topic": channel.topic,
            "message_encoding": channel.message_encoding,
        }
        for channel in channels
    ]
    return {
        "path": path_arg,
        "channels": channel_list,
        "message_count": int(stats.message_count) if stats is not None else 0,
        "channel_message_counts": {
            str(channel["id"]): int(raw_counts.get(channel["id"], 0))
            for channel in channel_list
        },
        "start_time_ns": int(stats.message_start_time) if stats is not None else None,
        "end_time_ns": int(stats.message_end_time) if stats is not None else None,
    }


def _topic_list(topics) -> list[str] | None:
    if topics is None:
        return None
    if isinstance(topics, str):
        return [topics]
    if isinstance(topics, list) and all(isinstance(item, str) for item in topics):
        return list(topics)
    invalid("topics must be a string or list of strings")


def _message_line(channel, message, path_arg: str) -> str:
    if channel.message_encoding not in JSON_MESSAGE_ENCODINGS:
        fail(
            "payload_decode_error",
            f"Unsupported message_encoding {channel.message_encoding!r} "
            f"for channel {channel.id} in {path_arg}",
            "",
        )
    try:
        payload = json.loads(message.data.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        fail(
            "payload_decode_error",
            f"Invalid JSON payload for channel {channel.id} in {path_arg}: {exc}",
            "",
        )
    return json.dumps({
        "channel_id": int(channel.id),
        "topic": channel.topic,
        "log_time_ns": int(message.log_time),
        "publish_time_ns": int(message.publish_time),
        "sequence": int(message.sequence),
        "payload": payload,
    }, ensure_ascii=False, separators=(",", ":"))


def read_messages_data(
    path_arg: str,
    topics=None,
    start_time_ns=None,
    end_time_ns=None,
    limit: int = DEFAULT_LIMIT,
) -> str:
    limit = validate_int_arg("limit", limit, 1)
    if limit > MAX_LIMIT:
        invalid(f"limit must be <= {MAX_LIMIT}")
    if start_time_ns is not None:
        start_time_ns = validate_int_arg("start_time_ns", start_time_ns, 0)
    if end_time_ns is not None:
        end_time_ns = validate_int_arg("end_time_ns", end_time_ns, 0)
    if (
        start_time_ns is not None
        and end_time_ns is not None
        and start_time_ns > end_time_ns
    ):
        invalid("start_time_ns must be <= end_time_ns")
    topic_list = _topic_list(topics)
    raw_abs = validate_read_path(path_arg)
    lines = []
    try:
        with open(raw_abs, "rb") as handle:
            reader = SeekingReader(
                handle,
                validate_crcs=True,
                record_size_limit=VERIFY_MAX_RECORD_BYTES,
            )
            for _schema, channel, message in reader.iter_messages(
                topics=topic_list,
                starting_at=start_time_ns,
                ending_before=end_time_ns,
                log_time_order=False,
            ):
                lines.append(_message_line(channel, message, path_arg))
                if len(lines) >= limit:
                    break
    except ToolError:
        raise
    except READ_ERRORS as exc:
        fail("read_failed", f"Failed to read {path_arg}: {exc}", "")
    return "\n".join(lines)


def _validate_channels(channels) -> list[dict]:
    if not isinstance(channels, list) or not channels:
        invalid("channels must be a non-empty array")
    normalized = []
    seen_ids = set()
    for index, item in enumerate(channels):
        if not isinstance(item, dict):
            invalid(f"channels[{index}] must be an object")
        channel_id = item.get("id")
        if (
            isinstance(channel_id, bool)
            or not isinstance(channel_id, int)
            or not (1 <= channel_id <= 65535)
        ):
            invalid(f"channels[{index}].id must be an integer 1..65535")
        if channel_id in seen_ids:
            invalid(f"duplicate channel id: {channel_id}")
        seen_ids.add(channel_id)
        topic = item.get("topic")
        if not isinstance(topic, str) or not topic:
            invalid(f"channels[{index}].topic must be a non-empty string")
        encoding = item.get("message_encoding", "json")
        if encoding == "application/json":
            encoding = "json"  # legacy alias; Foxglove needs json for schemaless JSON
        if encoding != "json":
            invalid(f"channels[{index}].message_encoding must be 'json'")
        normalized.append({
            "id": channel_id,
            "topic": topic,
            "message_encoding": encoding,
        })
    return normalized


def _validate_messages(messages, channels: list[dict]) -> list[dict]:
    if not isinstance(messages, list):
        invalid("messages must be an array")
    valid_ids = {item["id"] for item in channels}
    normalized = []
    for index, item in enumerate(messages):
        if not isinstance(item, dict):
            invalid(f"messages[{index}] must be an object")
        channel_id = item.get("channel_id")
        if (
            isinstance(channel_id, bool)
            or not isinstance(channel_id, int)
            or channel_id not in valid_ids
        ):
            invalid(f"messages[{index}].channel_id must reference an existing channel id")
        log_time = item.get("log_time_ns")
        if isinstance(log_time, bool) or not isinstance(log_time, int) or log_time < 0:
            invalid(f"messages[{index}].log_time_ns must be an integer >= 0")
        publish_time = item.get("publish_time_ns", log_time)
        if (
            isinstance(publish_time, bool)
            or not isinstance(publish_time, int)
            or publish_time < 0
        ):
            invalid(f"messages[{index}].publish_time_ns must be an integer >= 0")
        sequence = item.get("sequence", 0)
        if isinstance(sequence, bool) or not isinstance(sequence, int) or sequence < 0:
            invalid(f"messages[{index}].sequence must be an integer >= 0")
        if "payload" not in item:
            invalid(f"messages[{index}].payload is required")
        try:
            payload_bytes = json.dumps(item["payload"], ensure_ascii=False).encode("utf-8")
        except (TypeError, ValueError) as exc:
            invalid(f"messages[{index}].payload is not valid JSON: {exc}")
        normalized.append({
            "channel_id": channel_id,
            "log_time_ns": log_time,
            "publish_time_ns": publish_time,
            "sequence": sequence,
            "payload_bytes": payload_bytes,
        })
    return normalized


def _validate_options(options) -> dict:
    if options is None:
        options = {}
    if not isinstance(options, dict):
        invalid("options must be an object")
    compression = options.get("compression", "lz4")
    if compression not in ("lz4", "zstd", "none"):
        invalid("options.compression must be one of lz4, zstd, none")
    chunk_size = options.get("chunk_size_bytes", 262144)
    if isinstance(chunk_size, bool) or not isinstance(chunk_size, int) or chunk_size <= 0:
        invalid("options.chunk_size_bytes must be a positive integer")
    crc_enabled = options.get("crc_enabled", True)
    if not isinstance(crc_enabled, bool):
        invalid("options.crc_enabled must be a boolean")
    return {
        "compression": compression,
        "chunk_size_bytes": chunk_size,
        "crc_enabled": crc_enabled,
    }


def _write_mcap(handle, channels: list[dict], messages: list[dict], opts: dict) -> None:
    compression_map = {
        "lz4": CompressionType.LZ4,
        "zstd": CompressionType.ZSTD,
        "none": CompressionType.NONE,
    }
    writer = Writer(
        handle,
        chunk_size=opts["chunk_size_bytes"],
        compression=compression_map[opts["compression"]],
        index_types=IndexType.ALL,
        enable_crcs=opts["crc_enabled"],
        enable_data_crcs=opts["crc_enabled"],
    )
    writer.start()
    # shortcut: mcap 1.7 Writer.register_channel has no explicit-id parameter;
    # these pinned private fields inject the requested ids (upgrade when the
    # library exposes explicit channel ids).
    writer_channels = writer._Writer__channels
    chunk_builder = writer._Writer__chunk_builder
    stats = writer._Writer__statistics
    for channel in channels:
        record = Channel(
            id=channel["id"],
            topic=channel["topic"],
            message_encoding=channel["message_encoding"],
            schema_id=0,
            metadata={},
        )
        writer_channels[record.id] = record
        stats.channel_count += 1
        if chunk_builder is not None:
            chunk_builder.add_channel(record)
            writer._Writer__maybe_finalize_chunk()
        else:
            record.write(writer._Writer__record_builder)
    for message in messages:
        writer.add_message(
            message["channel_id"],
            message["log_time_ns"],
            message["payload_bytes"],
            message["publish_time_ns"],
            message["sequence"],
        )
    writer.finish()
    handle.flush()
    os.fsync(handle.fileno())


def _cleanup_write_paths(tmp: Path, final: Path, tmp_created: bool, final_linked: bool) -> None:
    if tmp_created:
        try:
            tmp.unlink()
        except OSError:
            pass
    if final_linked:
        try:
            final.unlink()
        except OSError:
            pass


def write_slice_data(path_arg: str, channels, messages, options=None) -> dict:
    channels_norm = _validate_channels(channels)
    messages_norm = _validate_messages(messages, channels_norm)
    opts = _validate_options(options)
    raw_abs, _root = validate_write_target(path_arg)
    tmp = Path(str(raw_abs) + ".tmp")
    tmp_created = False
    final_linked = False
    try:
        try:
            fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        except FileExistsError:
            fail("already_exists", f"Temporary write target already exists: {path_arg}", "")
        tmp_created = True
        with os.fdopen(fd, "wb") as handle:
            _write_mcap(handle, channels_norm, messages_norm, opts)
        digest = hashlib.sha256()
        with open(tmp, "rb") as reader_handle:
            for block in iter(lambda: reader_handle.read(1024 * 1024), b""):
                digest.update(block)
        try:
            os.link(tmp, raw_abs)
        except FileExistsError:
            fail("already_exists", f"Refusing to overwrite existing slice: {path_arg}", "")
        final_linked = True
        try:
            os.unlink(tmp)
            tmp_created = False
        except OSError:
            pass  # cleanup below retries; publish already succeeded
        dir_fd = os.open(raw_abs.parent, os.O_RDONLY)
        try:
            os.fsync(dir_fd)
        finally:
            os.close(dir_fd)
        return {
            "path": path_arg,
            "size_bytes": int(os.stat(raw_abs).st_size),
            "sha256": digest.hexdigest(),
            "channel_count": len(channels_norm),
            "message_count": len(messages_norm),
            "start_time_ns": min((m["log_time_ns"] for m in messages_norm), default=None),
            "end_time_ns": max((m["log_time_ns"] for m in messages_norm), default=None),
            "compression": opts["compression"],
            "chunk_size_bytes": opts["chunk_size_bytes"],
            "crc_enabled": opts["crc_enabled"],
        }
    except BaseException as exc:
        _cleanup_write_paths(tmp, raw_abs, tmp_created, final_linked)
        if isinstance(exc, ToolError) or not isinstance(exc, Exception):
            raise
        fail("write_failed", f"Failed to write {path_arg}: {exc}", "")
