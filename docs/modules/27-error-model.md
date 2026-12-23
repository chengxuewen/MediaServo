# Error Model

> Status: current wire error codes + design-state layers (updated 2026-12-16) | Related decisions: D-ERR-01, D-ERR-02 | Created per doc-audit M7

## Error Propagation

```
Host → [FlatBuffers ErrorPayload] → Server → [HTTP status + JSON body] → Client/Remote
```

Errors inside each crate must never leak directly across boundaries. The Component layer's `ComponentError` is the unified error type; when crossing process boundaries it is serialized into the FlatBuffers `ErrorPayload` (error code + context string).

## ComponentError (thiserror)

```rust
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    #[error("resource not found: {0}")]
    NotFound(String),
    #[error("initialization failed: {0}")]
    InitFailed(String),
    #[error("RPC timeout after {0}ms")]
    RpcTimeout(u64),
    #[error("channel closed")]
    ChannelClosed,
    #[error("component shutting down")]
    Shutdown,
    #[error("internal error: {0}")]
    Internal(String),
    #[error("not authorized: {0}")]
    Unauthorized(String),
    #[error("configuration invalid: {0}")]
    ConfigInvalid(String),
}
```

## Error Code Layering (D-ERR-02, design-state)

The historical layer ranges below are design guidance; the **wire code table** is authoritative for codes actually emitted by the Server today. `4xxx` currently mixes signaling, authz and discovery codes; `5xxx` is occupied by SFU internal errors (5000), not auth codes.

| Range | Design layer | Examples |
|-------|--------------|----------|
| 1xxx | Generic/Component | 1001 NotFound, 1002 InitFailed |
| 2xxx | Transport | 2001 ConnectionRefused, 2002 Timeout |
| 3xxx | Resources | 3001 StreamNotFound, 3002 RoomFull |
| 4xxx | Signaling / authz / discovery (wire range) | see wire table below |
| 5xxx | SFU internal errors (currently 5000) | 5000 SFU transport/consumer failure |
| 6xxx | Media | 6001 CodecUnsupported, 6002 EncoderFailed |

### Wire Signaling Error Codes (generated from code, authoritative)

`SignalingMessage::Error { code, message }` codes emitted by `crates/mediaservo-server/src/signaling.rs` and `admin.rs`:

| Code | Meaning | Code location |
|------|---------|---------------|
| 4000 | Transport connection failed / Produce requires a send transport | signaling.rs (RoomJoin/Produce/transport paths) |
| 4001 | Room join failed | signaling.rs (join error) |
| 4002 | Room full | signaling.rs (CoreError::RoomFull) |
| 4003 | PSK authentication failed / authentication required | signaling.rs (WS connect) |
| 4010 | Device authentication failure (bad device signature / auth envelope) | signaling.rs (device auth) |
| 4011 | JWT role unknown / role-less mapping failure (unknown role; terminal) | signaling.rs (WS role gate) |
| 4012 | Control DataProducer denied (role/dialect gate; terminal authorization) | signaling.rs (CreateDataProducer) |
| 4013 | JWT invalid or expired / missing role (terminal) | signaling.rs (WS JWT check) |
| 4031 | RoomJoin authorization denied (account Host-role join, viewer/non-control Remote slot, vehicle allowlist) | signaling.rs (RoomJoin) |
| 4032 | Floor command requires dialect 4 + account session and a `talk` room | signaling.rs / admin.rs (floor gates) |
| 4033 | Queue clear requires a dispatch account | signaling.rs (queue clear) |
| 4040 | Media-plane keyframe/consumer rejection (retryable, not auth family) | signaling.rs (consumer/keyframe path) |
| 4101 | Signaling protocol version unsupported (below `SIGNALING_PROTOCOL_MIN_SUPPORTED`) | signaling.rs (RoomJoin) |
| 5000 | SFU internal/transport error (transport create/connect/consumer failure) | signaling.rs + admin.rs SFU routes |

Notes:

- `4101` is **ProtocolVersionUnsupported** on the wire, not CameraNotFound. `CameraNotFound` is not emitted today; reserve a free non-colliding code when discovery errors are implemented. `4102`/`4103` in older design tables are likewise unassigned placeholders.
- `4099` is **not present** in current code; migrating `5000` → `4099` and `4003` → `5003` remains a separate signaling-protocol compatibility task (browsers route by the message `type` field, PIT-06).
- **Target (auth-unification v3.0 AU-D13 + F12, M3/0.2.0)**: `PskAuthFailed 4003` is retired with PSK removal; migration error code **4014** is frozen now into `CoreError`, `mediaservo-client` error classification, front-end TS mapping, this error table, and C ABI `mediaservo_err_t` mapping (do not reuse 4014 for anything else). Current behavior facts: missing role = 4013; unknown role = 4011; both fail-closed + audit. Until M3 the current 4003 behavior above stays authoritative.

## HTTP Status Mapping

```
ComponentError → HTTP status

NotFound         → 404
InitFailed       → 500
RpcTimeout       → 504
ChannelClosed    → 503
Shutdown         → 503
Internal(_)      → 500
Unauthorized(_)  → 401
ConfigInvalid(_) → 400
```

## Logging Conventions

- **ERROR**: InitFailed, Internal — requires human intervention
- **WARN**: RpcTimeout, ChannelClosed — retryable recovery
- **INFO**: Shutdown, NotFound — normal operation flow
- **Must include**: `component_id`, `request_id`, context

## Runtime Error Scenarios

> The codes in this section are design-level examples (2004/2005/2006/3005/4103/9004); the wire table above is authoritative for codes actually emitted today.

### Signal disconnect
- After a WebSocket disconnect, existing WebRTC connections are kept; ICE restart attempts to recover signaling.
- Timeout 30s → close the connection.
- Error code: 2004 SignalingDisconnected

### Transport disconnect (ICE)
- Graceful close (normal hang up): error code 2005 ConnectionClosed.
- Abnormal disconnect (network interruption): error code 2006 ConnectionLost.
- ICE restart attempts recovery automatically.

### Discovery timeout
- ONVIF/RTSP device discovery times out at 10s.
- Error code: 4103 DiscoveryTimeout

### Codec mismatch
- SDP negotiation finds no common codec → error code 3005 CodecNegotiationFailed.

### Config rollback barrier
- A new config crashes a component → roll back to the old config.
- A second failure → enter safe mode (minimal feature set).
- Error code: 9004 ConfigRollbackFailed

## Backpressure & Overflow Policy

### Encode queue full (D-ERR-03)
- Ring buffer, drop the oldest frame, keep keyframes.
- EncoderInputDropped counter.

### Push send buffer full (D-ERR-04)
- Bounded mpsc channel (cap 32); overflow → drop the oldest P frame.
- Signal lag counter.

### Backpressure propagation
- Sink → Processor → Source, via bounded channel capacities.
> The backpressure propagation design is implemented (D127-D134 Component architecture, consolidated-mvp plan)
