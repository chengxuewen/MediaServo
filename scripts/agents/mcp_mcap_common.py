"""Shared roots, boundary validation and small helpers for local-mcap."""

import json
import os
import stat
from pathlib import Path

from mcp.server.mcpserver.exceptions import ToolError

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SERVER_VERSION = "2.3.0"  # pinned MCP SDK version recorded by MCP registry

DEFAULT_READ_ROOT = Path(os.path.abspath(os.path.join(ROOT, "run", "diag")))
READ_ROOTS_ENV = "MEDIASERVO_MCAP_ROOTS"
WRITE_ROOTS_ENV = "MEDIASERVO_MCAP_WRITE_ROOTS"
LIVE_ENDPOINTS_ENV = "MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS"
DEFAULT_DURATION_MS = 2000
MAX_DURATION_MS = 10000
MAX_LIVE_MESSAGE_BYTES = 1024 * 1024
MAX_LIVE_TOTAL_BYTES = 4 * 1024 * 1024
LIVE_LEVELS = {"debug": 1, "info": 2, "warn": 3, "error": 4, "fatal": 5}
READ_HINT = "Hint: add that directory via MEDIASERVO_MCAP_ROOTS=<path> and restart the MCP server."
WRITE_HINT = (
    "Hint: add a writable directory via MEDIASERVO_MCAP_WRITE_ROOTS=<path> "
    "and restart the MCP server."
)

JSON_MESSAGE_ENCODINGS = ("json", "application/json")
FOXGLOVE_LOG_SCHEMA_NAME = "foxglove.Log"
FOXGLOVE_LOG_SCHEMA_ENCODING = "jsonschema"

DEFAULT_LIMIT = 200
MAX_LIMIT = 5000
VERIFY_MAX_SCAN_BYTES = 512 * 1024 * 1024
VERIFY_MAX_RECORD_BYTES = 16 * 1024 * 1024


def fail(code: str, message: str, hint: str = "") -> None:
    raise ToolError(json.dumps(
        {"error": {"code": code, "message": message, "hint": hint}},
        ensure_ascii=False,
    ))


def deny_read(path_arg: str, message: str) -> None:
    fail("access_denied", f"Access denied - {message}: {path_arg}", READ_HINT)


def deny_write(path_arg: str, message: str) -> None:
    fail("access_denied", f"Write denied - {message}: {path_arg}", WRITE_HINT)


def invalid(message: str) -> None:
    fail("invalid_argument", message, "")


def _env_root_paths(var_name: str) -> list[Path]:
    raw = os.environ.get(var_name, "")
    paths = []
    seen = set()
    for part in raw.split(os.pathsep):
        part = part.strip()
        if not part:
            continue
        path = Path(os.path.abspath(os.path.expanduser(part)))
        key = str(path.resolve())
        if key in seen:
            continue
        seen.add(key)
        paths.append(path)
    return paths


def _root_entry(path: Path, source: str) -> dict:
    return {
        "path": str(path),
        "source": source,
        "_abs": Path(os.path.abspath(str(path))),
        "_resolved": path.resolve(),
    }


def _read_root_entries() -> list[dict]:
    entries = [_root_entry(DEFAULT_READ_ROOT, "default")]
    seen = {str(DEFAULT_READ_ROOT.resolve())}
    for path in _env_root_paths(READ_ROOTS_ENV):
        key = str(path.resolve())
        if key not in seen:
            seen.add(key)
            entries.append(_root_entry(path, "env"))
    return entries


def _write_root_entries() -> list[dict]:
    return [_root_entry(path, "env") for path in _env_root_paths(WRITE_ROOTS_ENV)]


def allowed_read_roots() -> list[dict]:
    entries = _read_root_entries() + _write_root_entries()
    return list({str(entry["_resolved"]): entry for entry in entries}.values())


def _is_within(child: Path, root: Path) -> bool:
    return child == root or root in child.parents


def _no_symlink_components(base: Path, rel: Path) -> bool:
    cur = base
    for part in rel.parts:
        cur = cur / part
        try:
            info = os.lstat(cur)
        except FileNotFoundError:
            return True
        except OSError:
            return False
        if stat.S_ISLNK(info.st_mode):
            return False
    return True


def _lexical_path(path_arg: str) -> Path:
    if not isinstance(path_arg, str) or not path_arg:
        invalid("path must be a non-empty string")
    path = Path(path_arg).expanduser()
    if not path.is_absolute():
        path = Path(ROOT) / path
    return Path(os.path.abspath(str(path)))


def _check_slice_name(raw_abs: Path, path_arg: str, deny) -> None:
    name = raw_abs.name
    if name.endswith(".tmp") or name.endswith(".lock"):
        deny(path_arg, "unsealed or forbidden artifact")
    if not name.endswith(".mcap"):
        deny(path_arg, "path is not a .mcap slice")


def validate_read_path(path_arg: str) -> Path:
    raw_abs = _lexical_path(path_arg)
    _check_slice_name(raw_abs, path_arg, deny_read)
    raw_resolved = raw_abs.resolve()
    matched = False
    for root in allowed_read_roots():
        if not _is_within(raw_resolved, root["_resolved"]):
            continue
        for base in (root["_abs"], root["_resolved"]):
            try:
                rel = raw_abs.relative_to(base)
            except ValueError:
                continue
            if not _no_symlink_components(base, rel):
                deny_read(path_arg, "symlink path component rejected")
            matched = True
            break
        if matched:
            break
    if not matched:
        fail(
            "access_denied",
            f"Access denied - path outside allowed directories: {path_arg} not in allowed roots",
            READ_HINT,
        )
    try:
        info = os.lstat(raw_abs)
    except FileNotFoundError:
        fail("not_found", f"Not found: {path_arg}", "")
    except OSError as exc:
        fail("read_failed", f"Cannot stat {path_arg}: {exc}", "")
    if stat.S_ISLNK(info.st_mode):
        deny_read(path_arg, "symlink rejected")
    if not stat.S_ISREG(info.st_mode):
        deny_read(path_arg, "not a regular file")
    return raw_abs


def _validate_write_root(root: dict, path_arg: str) -> None:
    raw = root["_abs"]
    try:
        info = os.lstat(raw)
    except FileNotFoundError:
        fail("access_denied", f"Write denied - write root does not exist: {raw}", WRITE_HINT)
    except OSError as exc:
        fail("access_denied", f"Write denied - cannot stat write root {raw}: {exc}", WRITE_HINT)
    if stat.S_ISLNK(info.st_mode):
        fail("access_denied", f"Write denied - write root is a symlink: {raw}", WRITE_HINT)
    if not stat.S_ISDIR(info.st_mode):
        fail("access_denied", f"Write denied - write root is not a directory: {raw}", WRITE_HINT)
    if info.st_uid != os.geteuid():
        deny_write(path_arg, "write root is not owned by current user")
    if not (info.st_mode & stat.S_IWUSR) or not (info.st_mode & stat.S_IXUSR):
        fail("access_denied", f"Write denied - write root is not writable: {raw}", WRITE_HINT)
    resolved = root["_resolved"]
    for read_root in _read_root_entries():
        if _is_within(resolved, read_root["_resolved"]):
            deny_write(path_arg, "write root overlaps a read root")


def _validate_write_parents(root: dict, raw_abs: Path, path_arg: str) -> None:
    rel = raw_abs.relative_to(root["_abs"])
    cur = root["_abs"]
    for part in rel.parts[:-1]:
        cur = cur / part
        try:
            info = os.lstat(cur)
        except FileNotFoundError:
            fail("not_found", f"Parent directory missing for: {path_arg}", "")
        except OSError as exc:
            fail("write_failed", f"Cannot stat parent of {path_arg}: {exc}", "")
        if stat.S_ISLNK(info.st_mode):
            deny_write(path_arg, "symlink parent directory rejected")
        if not stat.S_ISDIR(info.st_mode):
            deny_write(path_arg, "parent is not a directory")
        if info.st_uid != os.geteuid():
            deny_write(path_arg, "parent directory not owned by current user")


def validate_write_target(path_arg: str) -> tuple[Path, dict]:
    raw_abs = _lexical_path(path_arg)
    _check_slice_name(raw_abs, path_arg, deny_write)
    write_roots = _write_root_entries()
    if not write_roots:
        deny_write(path_arg, "no write roots configured")
    matched = next(
        (root for root in write_roots if _is_within(raw_abs, root["_abs"])),
        None,
    )
    if matched is None:
        deny_write(path_arg, "path outside write roots")
    _validate_write_root(matched, path_arg)
    _validate_write_parents(matched, raw_abs, path_arg)
    try:
        info = os.lstat(raw_abs)
    except FileNotFoundError:
        info = None
    except OSError as exc:
        fail("write_failed", f"Cannot stat target {path_arg}: {exc}", "")
    if info is not None:
        if stat.S_ISLNK(info.st_mode):
            deny_write(path_arg, "symlink target rejected")
        if not stat.S_ISREG(info.st_mode):
            deny_write(path_arg, "target is not a regular file")
        fail("already_exists", f"Refusing to overwrite existing slice: {path_arg}", "")
    raw_resolved = raw_abs.resolve()
    if not _is_within(raw_resolved, matched["_resolved"]):
        deny_write(path_arg, "path resolves outside write root")
    for read_root in _read_root_entries():
        if _is_within(raw_resolved, read_root["_resolved"]):
            deny_write(path_arg, "target is inside a read root")
    return raw_abs, matched


def list_roots_data() -> dict:
    return {
        "read_roots": [
            {"path": entry["path"], "source": entry["source"]}
            for entry in _read_root_entries()
        ],
        "write_roots": [
            {"path": entry["path"], "source": entry["source"]}
            for entry in _write_root_entries()
        ],
    }


def validate_int_arg(name: str, value, minimum: int | None = None) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        invalid(f"{name} must be an integer")
    if minimum is not None and value < minimum:
        invalid(f"{name} must be >= {minimum}")
    return value
