"""Live Foxglove bridge selftest orchestrator for local-mcap."""

from mcp_selftest_mcap_live_core import (
    check_live_endpoint_parsing,
    check_live_filters_and_bounds,
    check_live_mock_bridge,
)
from mcp_selftest_mcap_live_mcp import (
    check_live_mcp_and_multi_endpoint,
    check_live_resource_cleanup,
    check_live_server_profile,
)
from mcp_selftest_mcap_live_protocol import check_live_protocol_robustness


def check_live(ctx):
    check_live_endpoint_parsing()
    check_live_mock_bridge()
    check_live_filters_and_bounds()
    check_live_protocol_robustness()
    check_live_server_profile()
    check_live_mcp_and_multi_endpoint(ctx)
    check_live_resource_cleanup()
