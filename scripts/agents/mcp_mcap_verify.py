"""Streaming integrity verification for local-mcap slices."""

import json
import struct

from mcap.exceptions import (
    DecoderNotFoundError,
    EndOfFile,
    InvalidMagic,
    RecordLengthLimitExceeded,
    UnsupportedCompressionError,
)
from mcap.records import Channel, Chunk, DataEnd, Footer, Header, Message, Schema
from mcap.stream_reader import CRCValidationError, StreamReader, breakup_chunk

from mcp_mcap_common import (
    FOXGLOVE_LOG_SCHEMA_ENCODING,
    FOXGLOVE_LOG_SCHEMA_NAME,
    JSON_MESSAGE_ENCODINGS,
    VERIFY_MAX_RECORD_BYTES,
    VERIFY_MAX_SCAN_BYTES,
    fail,
    validate_read_path,
)


class _VerifyState:
    def __init__(self):
        self.channels: dict[int, dict] = {}
        self.channel_schema_ids: dict[int, int] = {}
        self.schemas: dict[int, dict] = {}
        self.log_channels: list[int] = []
        self.counts: dict[int, int] = {}
        self.message_count = 0
        self.min_time = None
        self.max_time = None
        self.errors: list[dict] = []
        self.warnings: list[dict] = []
        self.has_header = False
        self.has_footer = False
        self.has_summary = False
        self.has_data_end = False
        self.lossy = False
        self.warned_encodings: set[tuple[int, str]] = set()
        self.missing_channels: set[int] = set()

    def error(self, code: str, message: str, offset=None) -> None:
        item = {"code": code, "message": message}
        if offset is not None:
            item["offset"] = int(offset)
        self.errors.append(item)

    def warning(self, code: str, message: str) -> None:
        self.warnings.append({"code": code, "message": message})

    def channel(self, record) -> dict:
        channel_id = int(record.id)
        if channel_id not in self.channels:
            self.channels[channel_id] = {
                "id": channel_id,
                "topic": record.topic,
                "message_encoding": record.message_encoding,
            }
            self.channel_schema_ids[channel_id] = int(record.schema_id)
            self.counts.setdefault(channel_id, 0)
            if record.topic == "/diag/log" or record.topic.startswith("/diag/log/"):
                self.log_channels.append(channel_id)
        return self.channels[channel_id]

    def schema(self, record) -> None:
        self.schemas[int(record.id)] = {
            "name": record.name,
            "encoding": record.encoding,
        }

    def validate_log_schemas(self) -> None:
        for channel_id in self.log_channels:
            topic = self.channels[channel_id]["topic"]
            schema_id = self.channel_schema_ids.get(channel_id, 0)
            if schema_id == 0:
                self.warning(
                    "foxglove_log_schema_missing",
                    f"log channel {channel_id} ({topic}) has no foxglove.Log schema; "
                    "Foxglove Log panel requires schema 'foxglove.Log'",
                )
                continue
            schema = self.schemas.get(schema_id)
            if schema is None:
                self.warning(
                    "foxglove_log_schema_mismatch",
                    f"log channel {channel_id} ({topic}) references schema {schema_id} "
                    "that is missing from the slice; Foxglove Log panel requires schema "
                    "'foxglove.Log' (jsonschema)",
                )
            elif (
                schema["name"] != FOXGLOVE_LOG_SCHEMA_NAME
                or schema["encoding"] != FOXGLOVE_LOG_SCHEMA_ENCODING
            ):
                self.warning(
                    "foxglove_log_schema_mismatch",
                    f"log channel {channel_id} ({topic}) references schema "
                    f"{schema['name']!r} ({schema['encoding']!r}); Foxglove Log panel "
                    "requires schema 'foxglove.Log' (jsonschema)",
                )

    def message(self, record, offset) -> None:
        channel_id = int(record.channel_id)
        self.message_count += 1
        self.counts[channel_id] = self.counts.get(channel_id, 0) + 1
        log_time = int(record.log_time)
        if self.min_time is None or log_time < self.min_time:
            self.min_time = log_time
        if self.max_time is None or log_time > self.max_time:
            self.max_time = log_time
        channel = self.channels.get(channel_id)
        if channel is None:
            if channel_id not in self.missing_channels:
                self.missing_channels.add(channel_id)
                self.error(
                    "container_malformed",
                    f"message references unknown channel {channel_id}",
                    offset,
                )
            return
        encoding = channel["message_encoding"]
        if encoding not in JSON_MESSAGE_ENCODINGS:
            key = (channel_id, encoding)
            if key not in self.warned_encodings:
                self.warned_encodings.add(key)
                self.warning(
                    "unsupported_payload_encoding",
                    f"channel {channel_id} uses non-JSON encoding {encoding!r}",
                )
            return
        if encoding == "application/json":
            key = (channel_id, encoding)
            if key not in self.warned_encodings:
                self.warned_encodings.add(key)
                self.warning(
                    "legacy_json_encoding",
                    f"channel {channel_id} uses legacy message_encoding 'application/json'; "
                    "Foxglove expects 'json' for schemaless JSON",
                )
        try:
            json.loads(record.data.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            self.error(
                "payload_decode_error",
                f"invalid JSON payload on channel {channel_id}: {exc}",
                offset,
            )

    def record(self, record, offset) -> None:
        if isinstance(record, Schema):
            self.schema(record)
        elif isinstance(record, Channel):
            self.channel(record)
        elif isinstance(record, Message):
            self.message(record, offset)
        elif isinstance(record, DataEnd):
            self.has_data_end = True
        elif isinstance(record, Footer):
            self.has_footer = True
            self.has_summary = bool(getattr(record, "summary_start", 0))


class _ScanLimitExceeded(Exception):
    pass


class _ShortRead(Exception):
    pass


class _CountingReader:
    def __init__(self, handle, limit: int):
        self._handle = handle
        self._limit = limit
        self.count = 0

    def read(self, size: int = -1) -> bytes:
        data = self._handle.read(size)
        if data:
            self.count += len(data)
            if self.count > self._limit:
                raise _ScanLimitExceeded()
            if size > 0 and len(data) < size:
                raise _ShortRead()
        return data


def _consume_chunk(state: _VerifyState, record: Chunk, offset: int) -> bool:
    """Validate one chunk; return False when a fatal chunk error stops the scan."""
    compression = getattr(record, "compression", "")
    if compression not in ("", "none", "lz4", "zstd"):
        state.error(
            "unsupported_compression",
            f"unsupported chunk compression {compression!r}",
            offset,
        )
        return False
    try:
        inner_records = breakup_chunk(record, validate_crc=True)
    except CRCValidationError as exc:
        state.error("crc_mismatch", str(exc), offset)
        return False
    except (UnsupportedCompressionError, DecoderNotFoundError) as exc:
        state.error("unsupported_compression", str(exc), offset)
        return False
    except (EndOfFile, struct.error) as exc:
        state.error("truncated_record", f"truncated chunk: {exc}", offset)
        state.lossy = True
        return False
    except Exception as exc:
        state.error("container_malformed", f"invalid chunk: {exc}", offset)
        return False
    for inner in inner_records:
        state.record(inner, offset)
    return True


def _stream_error(state: _VerifyState, exc: Exception, stream: _CountingReader,
                  max_scan_bytes: int) -> None:
    if isinstance(exc, _ScanLimitExceeded):
        state.error(
            "scan_limit_exceeded",
            f"scan byte budget exceeded: {max_scan_bytes} bytes",
            stream.count,
        )
        state.lossy = True
    elif isinstance(exc, _ShortRead):
        if not state.has_header:
            state.error("container_malformed", "missing Header record", stream.count)
        else:
            state.error("truncated_record", "unexpected EOF in the middle of a record", stream.count)
            state.lossy = True
    elif isinstance(exc, RecordLengthLimitExceeded):
        state.error("record_too_large", str(exc), stream.count)
    elif isinstance(exc, InvalidMagic):
        state.error("container_malformed", str(exc), 0)
    elif isinstance(exc, EndOfFile):
        if not state.has_header:
            state.error("container_malformed", "missing Header record", stream.count)
        elif state.has_data_end and not state.has_footer:
            state.error("missing_footer", "file ended before Footer record", stream.count)
            state.lossy = True
        else:
            state.error("truncated_record", "unexpected end of file", stream.count)
            state.lossy = True
    elif isinstance(exc, CRCValidationError):
        state.error("crc_mismatch", str(exc), stream.count)
    elif isinstance(exc, (UnsupportedCompressionError, DecoderNotFoundError)):
        state.error("unsupported_compression", str(exc), stream.count)
    else:
        # McapError, struct.error, and any unexpected parser error.
        state.error("container_malformed", str(exc), stream.count)


def _verify_stream(handle, max_scan_bytes: int) -> _VerifyState:
    state = _VerifyState()
    stream = _CountingReader(handle, max_scan_bytes)
    stopped = False
    try:
        reader = StreamReader(
            stream,
            emit_chunks=True,
            validate_crcs=True,
            record_size_limit=VERIFY_MAX_RECORD_BYTES,
        )
        first = True
        for record in reader.records:
            offset = stream.count
            if first:
                first = False
                if not isinstance(record, Header):
                    state.error(
                        "container_malformed",
                        f"first record is not Header: {type(record).__name__}",
                        offset,
                    )
                    stopped = True
                    break
                state.has_header = True
                continue
            if isinstance(record, Chunk):
                if not _consume_chunk(state, record, offset):
                    stopped = True
                    break
            else:
                state.record(record, offset)
    except Exception as exc:
        _stream_error(state, exc, stream, max_scan_bytes)
        stopped = True
    if not state.has_footer and not stopped and not state.errors:
        state.error("missing_footer", "file ended before Footer record", stream.count)
        state.lossy = True
    state.validate_log_schemas()
    return state


def verify_slice_data(path_arg: str, max_scan_bytes: int = VERIFY_MAX_SCAN_BYTES) -> dict:
    raw_abs = validate_read_path(path_arg)
    try:
        with open(raw_abs, "rb") as handle:
            state = _verify_stream(handle, max_scan_bytes)
    except OSError as exc:
        fail("read_failed", f"Failed to read {path_arg}: {exc}", "")
    return {
        "path": path_arg,
        "ok": not state.errors,
        "lossy": bool(state.lossy),
        "has_header": bool(state.has_header),
        "has_footer": bool(state.has_footer),
        "has_summary": bool(state.has_summary),
        "has_data_end": bool(state.has_data_end),
        "channels": [
            state.channels[channel_id] for channel_id in sorted(state.channels)
        ],
        "message_count": int(state.message_count),
        "channel_message_counts": {
            str(channel_id): int(state.counts.get(channel_id, 0))
            for channel_id in sorted(set(state.channels) | set(state.counts))
        },
        "start_time_ns": state.min_time,
        "end_time_ns": state.max_time,
        "errors": state.errors,
        "warnings": state.warnings,
    }
