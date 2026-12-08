//! Field error types.

use mediaservo_deck::DeckError;
use mediaservo_link::LinkError;

/// Errors for the field composition SDK (contract §4).
///
/// `#[non_exhaustive]`: new variants may be added within a MAJOR; downstream matches must
/// carry a wildcard arm.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FieldError {
    /// Signaling/WS layer failure (connect, attach, send/receive).
    #[error("link: {0}")]
    Link(#[from] LinkError),
    /// Deck-layer interop failure (the record/playback surface).
    #[error("deck: {0}")]
    Deck(#[from] DeckError),
    /// Peer-connection/track failure (offer/answer, ICE, transceiver, data channel).
    #[error("webrtc: {0}")]
    WebRtc(String),
    /// Codec negotiation failure or an unsupported codec (e.g. pull requires VP8).
    #[error("codec: {0}")]
    Codec(String),
    /// The session is already closed; the call had no effect.
    #[error("closed")]
    Closed,
    /// Called out of order (publish before connect, pull before publish, ...).
    #[error("invalid_state: {0}")]
    InvalidState(String),
}
