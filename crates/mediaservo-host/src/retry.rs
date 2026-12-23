//! Shared gateway signaling retry helper for host child processes (audio / emergency).
//!
//! `connect_until_ready` retries retryable gateway-not-ready / connection-refused / WS IO
//! errors with exponential backoff + ±25% jitter until success or the shutdown signal.
//! Non-retryable errors (enroll pending, auth denied, protocol/parse) fail fast.

use std::future::Future;
use std::time::Duration;

use mediaservo_link::{LinkError, SignalClient, SignalSession};

/// Backoff base for the first retry.
pub const RETRY_BASE_DELAY: Duration = Duration::from_millis(250);
/// Backoff ceiling.
pub const RETRY_MAX_DELAY: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum RetryLoopError {
    /// SIGTERM/SIGINT arrived while waiting/retrying: caller exits cleanly (code 0).
    Cancelled,
    /// Non-retryable error (or error after classification): fail fast.
    Fatal(LinkError),
}

/// Classify a signaling connect error: transient gateway-not-ready / IO errors retry;
/// configuration/auth/protocol errors fail fast.
pub fn is_retryable_connect_error(err: &LinkError) -> bool {
    match err {
        LinkError::EnrollPending { .. } => false,
        LinkError::Signal(msg) => {
            let m = msg.to_ascii_lowercase();
            if m.contains("auth denied")
                || m.contains("parse")
                || m.contains("unexpected")
                || m.contains("invalid")
                || m.contains("requires --identity-dir") || m.contains("device identity")
                || m.contains("missing")
            {
                return false;
            }
            m.contains("gateway not connected")
                || m.contains("[4031]")
                || m.contains("connection refused")
                || m.contains("io error")
                || m.contains("connection closed")
                || m.contains("closed during")
                || m.contains("[5001]")
                || m.contains("timed out")
                || m.contains("timeout")
                || m.contains("connect ws")
                || m.contains("connect wss")
                || m.starts_with("connect ")
                || m.contains("send auth")
                || m.contains("auth read")
        }
        _ => false,
    }
}

/// Pure exponential backoff with jitter fraction in [-0.25, 0.25].
pub fn backoff_delay(attempt: u32, base: Duration, max: Duration, jitter_fraction: f64) -> Duration {
    let exp = base.saturating_mul(2u32.saturating_pow(attempt.min(30)));
    let capped = exp.min(max);
    let factor = (1.0 + jitter_fraction.clamp(-0.25, 0.25)).max(0.01);
    capped.mul_f64(factor)
}

fn jitter_fraction() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0) as f64;
    ((nanos / 1_000_000_000.0) - 0.5) * 0.5
}

/// Generic retry loop (test seam): retry retryable errors until success or shutdown.
pub async fn retry_until_connected<T, C, Fut, Sh>(
    mut attempt_fn: C,
    base: Duration,
    max: Duration,
    shutdown: Sh,
) -> Result<T, RetryLoopError>
where
    C: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<T, LinkError>>,
    Sh: Future<Output = ()>,
{
    tokio::pin!(shutdown);
    let mut attempt = 0u32;
    loop {
        let result = tokio::select! {
            biased;
            _ = &mut shutdown => return Err(RetryLoopError::Cancelled),
            res = attempt_fn(attempt) => res,
        };
        match result {
            Ok(session) => return Ok(session),
            Err(e) if is_retryable_connect_error(&e) => {
                let delay = backoff_delay(attempt, base, max, jitter_fraction());
                tracing::warn!(
                    attempt = attempt + 1,
                    delay_ms = delay.as_millis() as u64,
                    error = %e,
                    "gateway connect failed (retryable) — retrying"
                );
                tokio::select! {
                    biased;
                    _ = &mut shutdown => return Err(RetryLoopError::Cancelled),
                    _ = tokio::time::sleep(delay) => {}
                }
                attempt = attempt.saturating_add(1);
            }
            Err(e) => {
                tracing::error!(attempt = attempt + 1, error = %e, "gateway connect failed (non-retryable)");
                return Err(RetryLoopError::Fatal(e));
            }
        }
    }
}

/// Production entry: retry `client.connect()` until ready or shutdown.
pub async fn connect_until_ready<Sh>(
    client: &SignalClient,
    base: Duration,
    max: Duration,
    shutdown: Sh,
) -> Result<SignalSession, RetryLoopError>
where
    Sh: Future<Output = ()>,
{
    retry_until_connected(|_| client.connect(), base, max, shutdown).await
}

/// SIGINT/SIGTERM shutdown future (unix: terminate or interrupt; ctrl_c fallback elsewhere).
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = sigterm.recv() => {}
            }
        } else {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn retryable_classification_matrix() {
        let retryable = [
            LinkError::Signal("connect ws://127.0.0.1:17980/ws: IO error: Connection refused".into()),
            LinkError::Signal("room join failed [5001]: gateway not connected to server".into()),
            LinkError::Signal("connection closed during auth".into()),
            LinkError::Signal("read timed out".into()),
            LinkError::Signal("room join failed [4031]: cannot join room".into()),
        ];
        for e in retryable {
            assert!(is_retryable_connect_error(&e), "should retry: {e}");
        }
        let fatal = [
            LinkError::EnrollPending { device_id: "d".into() },
            LinkError::Signal("auth denied [401]: bad psk".into()),
            LinkError::Signal("parse auth response: bad json".into()),
            LinkError::Signal("unexpected auth message".into()),
            LinkError::Attach("bad token".into()),
        ];
        for e in fatal {
            assert!(!is_retryable_connect_error(&e), "should fail fast: {e}");
        }
    }

    #[test]
    fn backoff_is_exponential_capped_and_jittered() {
        let base = Duration::from_millis(250);
        let max = Duration::from_secs(30);
        assert_eq!(backoff_delay(0, base, max, 0.0), Duration::from_millis(250));
        assert_eq!(backoff_delay(1, base, max, 0.0), Duration::from_millis(500));
        assert_eq!(backoff_delay(2, base, max, 0.0), Duration::from_secs(1));
        assert_eq!(backoff_delay(20, base, max, 0.0), Duration::from_secs(30));
        let jittered = backoff_delay(2, base, max, 0.25);
        assert_eq!(jittered, Duration::from_millis(1250));
        let low = backoff_delay(2, base, max, -0.25);
        assert_eq!(low, Duration::from_millis(750));
    }

    #[tokio::test]
    async fn retry_loop_retries_retryable_until_success() {
        let calls = Arc::new(AtomicU32::new(0));
        let c = calls.clone();
        let out: Result<u32, RetryLoopError> = retry_until_connected(
            move |attempt| {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    if attempt < 2 {
                        Err(LinkError::Signal("gateway not connected to server".into()))
                    } else {
                        Ok(42)
                    }
                }
            },
            Duration::from_millis(1),
            Duration::from_millis(2),
            std::future::pending::<()>(),
        )
        .await;
        assert_eq!(out.unwrap(), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn retry_loop_fails_fast_on_non_retryable() {
        let calls = Arc::new(AtomicU32::new(0));
        let c = calls.clone();
        let out: Result<u32, RetryLoopError> = retry_until_connected(
            move |_| {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Err(LinkError::Signal("auth denied [401]: bad".into()))
                }
            },
            Duration::from_millis(1),
            Duration::from_millis(2),
            std::future::pending::<()>(),
        )
        .await;
        assert!(matches!(out, Err(RetryLoopError::Fatal(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn retry_loop_is_cancelled_by_shutdown() {
        let calls = Arc::new(AtomicU32::new(0));
        let c = calls.clone();
        let shutdown = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
        };
        tokio::pin!(shutdown);
        let out: Result<u32, RetryLoopError> = retry_until_connected(
            move |_| {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Err(LinkError::Signal("connection refused".into()))
                }
            },
            Duration::from_millis(5),
            Duration::from_millis(10),
            shutdown,
        )
        .await;
        assert!(matches!(out, Err(RetryLoopError::Cancelled)));
        assert!(calls.load(Ordering::SeqCst) >= 1);
    }
}
