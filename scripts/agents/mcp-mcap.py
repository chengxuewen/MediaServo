#!/usr/bin/env python3
"""local-mcap MCP server: local MCAP + live Foxglove bridge read leg.

Read tools enforce the root boundary (read roots + write roots); write_slice
only publishes new files atomically inside explicit sandbox write roots and
never touches live run/diag. Live tools only connect to allowlisted loopback
ws endpoints and return bounded read-only snapshots. Debug flags (--probe/
--read/--describe/--write-slice/--verify) are CLI-only, not MCP tools.
"""

import argparse
import functools
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

from mcp.server.mcpserver import MCPServer  # noqa: E402
from mcp.server.mcpserver.exceptions import ToolError  # noqa: E402
from mcp.shared.exceptions import MCPError  # noqa: E402
from mcp.types import CallToolResult, TextContent  # noqa: E402
from mcp_types import INVALID_PARAMS  # noqa: E402

from mcp_mcap_common import (  # noqa: E402
    DEFAULT_DURATION_MS,
    DEFAULT_LIMIT,
    SERVER_VERSION,
    fail,
    list_roots_data,
)
from mcp_mcap_live import (  # noqa: E402
    list_live_channels_data,
    read_live_data,
)
from mcp_mcap_store import (  # noqa: E402
    describe_slice_data,
    list_slices_data,
    read_messages_data,
    write_slice_data,
)
from mcp_mcap_verify import verify_slice_data  # noqa: E402


def _guard_tool(fn):
    """Return the fixed JSON error object verbatim inside an isError result."""
    @functools.wraps(fn)
    def guarded(*args, **kwargs):
        try:
            return fn(*args, **kwargs)
        except ToolError as exc:
            return CallToolResult(
                content=[TextContent(type="text", text=str(exc))],
                is_error=True,
            )

    return guarded


class _LocalMcapServer(MCPServer):
    async def _handle_call_tool(self, ctx, params):
        # Unknown tool is a protocol-level error per the MCP tools spec; the
        # bundled SDK otherwise wraps it as an isError result.
        if self._tool_manager.get_tool(params.name) is None:
            raise MCPError(code=INVALID_PARAMS, message=f"Unknown tool: {params.name}")
        return await super()._handle_call_tool(ctx, params)


def _json_text(value) -> str:
    return json.dumps(value, ensure_ascii=False)


def build_server() -> MCPServer:
    server = _LocalMcapServer("local-mcap", version=SERVER_VERSION)

    @server.tool()
    @_guard_tool
    def list_roots() -> str:
        """List the effective MCAP read roots and sandbox write roots."""
        return _json_text(list_roots_data())

    @server.tool()
    @_guard_tool
    def list_slices() -> str:
        """List sealed .mcap slices under the allowed roots."""
        return _json_text(list_slices_data())

    @server.tool()
    @_guard_tool
    def describe_slice(path: str) -> str:
        """Describe a sealed slice's channels, message counts and time range."""
        return _json_text(describe_slice_data(path))

    @server.tool()
    @_guard_tool
    def read_messages(
        path: str,
        topics: str | list[str] | None = None,
        start_time_ns: int | None = None,
        end_time_ns: int | None = None,
        limit: int = DEFAULT_LIMIT,
    ) -> str:
        """Read schemaless JSON messages as ndjson within [start_time_ns, end_time_ns)."""
        return read_messages_data(path, topics, start_time_ns, end_time_ns, limit)

    @server.tool()
    @_guard_tool
    def write_slice(
        path: str,
        channels: list[dict],
        messages: list[dict],
        options: dict | None = None,
    ) -> str:
        """Atomically create a new JSON-only slice under an explicit write root."""
        return _json_text(write_slice_data(path, channels, messages, options))

    @server.tool()
    @_guard_tool
    def verify_slice(path: str) -> str:
        """Stream-verify a sealed slice and return a structured integrity result."""
        return _json_text(verify_slice_data(path))

    @server.tool()
    @_guard_tool
    def list_live_channels(endpoint: str | None = None) -> str:
        """List channels advertised by an allowlisted loopback Foxglove bridge."""
        return _json_text(list_live_channels_data(endpoint))

    @server.tool()
    @_guard_tool
    def read_live(
        topics: list[str],
        endpoint: str | None = None,
        duration_ms: int = DEFAULT_DURATION_MS,
        limit: int = DEFAULT_LIMIT,
        min_level: str | None = None,
    ) -> str:
        """Read bounded live messages from an allowlisted loopback Foxglove bridge."""
        return _json_text(read_live_data(
            topics=topics,
            endpoint=endpoint,
            duration_ms=duration_ms,
            limit=limit,
            min_level=min_level,
        ))

    return server


def _print_tool_error(exc: ToolError) -> None:
    print(str(exc))


def _run_probe() -> int:
    print(f"local-mcap {SERVER_VERSION}")
    print(_json_text(list_roots_data()))
    try:
        slices = list_slices_data()
        print(_json_text(slices))
        for root in slices.get("roots", []):
            if not root.get("slices"):
                continue
            sample = root["slices"][0]["path"]
            for call in (
                lambda: _json_text(describe_slice_data(sample)),
                lambda: read_messages_data(sample, limit=1),
            ):
                try:
                    print(call())
                except ToolError as exc:
                    _print_tool_error(exc)
            return 0
    except ToolError as exc:
        _print_tool_error(exc)
    return 0


def _run_debug(args) -> int:
    try:
        if args.probe:
            return _run_probe()
        if args.describe:
            print(_json_text(describe_slice_data(args.describe)))
            return 0
        if args.read:
            print(read_messages_data(args.read))
            return 0
        if args.write_slice:
            if not args.fixture:
                fail("invalid_argument", "--write-slice requires --fixture", "")
            with open(args.fixture, encoding="utf-8") as fixture_handle:
                fixture = json.load(fixture_handle)
            if not isinstance(fixture, dict):
                raise ValueError("fixture must be a JSON object")
            print(_json_text(write_slice_data(
                args.write_slice,
                fixture.get("channels"),
                fixture.get("messages"),
                fixture.get("options"),
            )))
            return 0
        if args.verify:
            print(_json_text(verify_slice_data(args.verify)))
            return 0
    except ToolError as exc:
        _print_tool_error(exc)
        return 1
    except (OSError, ValueError) as exc:
        print(_json_text({
            "error": {"code": "invalid_argument", "message": str(exc), "hint": ""}
        }))
        return 1
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="local-mcap MCP server")
    parser.add_argument("--probe", action="store_true")
    parser.add_argument("--read", metavar="PATH")
    parser.add_argument("--describe", metavar="PATH")
    parser.add_argument("--write-slice", metavar="PATH")
    parser.add_argument("--fixture", metavar="PATH")
    parser.add_argument("--verify", metavar="PATH")
    args = parser.parse_args(argv)
    if any((args.probe, args.read, args.describe, args.write_slice, args.verify)):
        return _run_debug(args)
    build_server().run(transport="stdio")
    return 0


if __name__ == "__main__":
    sys.exit(main())
