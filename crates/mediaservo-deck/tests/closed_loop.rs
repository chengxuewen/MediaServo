//! Deck closed-loop e2e: CameraSource → FrameBus transport → Recorder to disk.
//!
//! Verifies the minimal loop "capture → transport → record" (user-confirmed Phase 2 scope).
//! Requires `backend-ffmpeg` + link FrameBus capability.

#![cfg(feature = "backend-ffmpeg")]

use std::time::Duration;

use mediaservo_codec::codec::PixelFormat;
use mediaservo_codec::frame::VideoFrame;
use mediaservo_deck::record::{RecordOptions, Recorder, VideoCodec};
use mediaservo_deck::source::{CameraSource, CaptureOptions, DeviceId};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn token(role: Role, node_id: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

/// VideoFrame(I420) → flat payload (Y+U+V contiguous).
fn frame_to_payload(f: &VideoFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(f.plane_data(0).unwrap().len() * 3 / 2);
    for i in 0..3 {
        out.extend_from_slice(f.plane_data(i).unwrap());
    }
    out
}

/// payload → VideoFrame (flat I420, assumes compact stride == width).
fn payload_to_frame(meta: &FrameMeta, payload: &[u8]) -> VideoFrame {
    let w = meta.width as usize;
    let h = meta.height as usize;
    let y = w * h;
    let uv = (w / 2) * (h / 2);
    VideoFrame {
        format: mediaservo_codec::codec::VideoFormat {
            width: meta.width,
            height: meta.height,
            pixel_format: PixelFormat::Yuv420p,
        },
        planes: vec![
            mediaservo_codec::frame::Plane { data: payload[..y].to_vec(), stride: w as u32 },
            mediaservo_codec::frame::Plane {
                data: payload[y..y + uv].to_vec(),
                stride: (w / 2) as u32,
            },
            mediaservo_codec::frame::Plane {
                data: payload[y + uv..y + 2 * uv].to_vec(),
                stride: (w / 2) as u32,
            },
        ],
        pts: meta.ts_mono_ns / 1000,
        keyframe: meta.is_keyframe,
    }
}

#[tokio::test]
async fn camera_framebus_recorder_roundtrip() {
    let suffix = std::process::id();
    let topic = FrameTopic::new(format!("video/raw/deck-e2e-{suffix}"));
    let dir = std::env::temp_dir().join("deck-closed-loop");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join("loop.mp4");
    let _ = std::fs::remove_file(&path);

    // ── Capture side ─────────────────────────────────
    let (tok_cap, vk_cap) = token(Role::Capture, "deck-capture");
    let cap_bus = FrameBus::attach("", &tok_cap, &vk_cap).expect("capture attach");
    let mut cam =
        CameraSource::open(DeviceId("stub:test-camera".into()), CaptureOptions::default())
            .expect("open cam");
    let opts = CaptureOptions { resolution: Some((320, 240)), framerate: Some(30), format: None };
    let mut cam_frames = cam.start(&opts).expect("cam start");

    // Frame publish pump: CameraSource frames → FrameBus publish (flat I420).
    // FrameBus is not Clone — the publish pump holds an Arc (publish is &self).
    // End condition: source frames end OR stop signal (same pattern as the recorder).
    let pub_bus = std::sync::Arc::new(cap_bus);
    let pub_topic = topic.clone();
    let pub_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pub_stop_task = std::sync::Arc::clone(&pub_stop);
    let pub_task = tokio::spawn(async move {
        let mut seq: u64 = 0;
        loop {
            if pub_stop_task.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            match tokio::time::timeout(Duration::from_millis(50), cam_frames.recv()).await {
                Ok(Some(f)) => {
                    let meta = FrameMeta {
                        seq,
                        width: f.format.width,
                        height: f.format.height,
                        format: 1,  // I420
                        version: 1, // canonical MSF1 pixel wire major
                        is_keyframe: seq.is_multiple_of(30),
                        ts_mono_ns: f.pts * 1000,
                        ts_epoch_ns: 0,
                    };
                    let payload = frame_to_payload(&f);
                    let Some(ext) = mediaservo_link::frame_v1::ext_for_packed_i420(
                        meta.width,
                        meta.height,
                        payload.len(),
                    ) else {
                        tracing::error!("bad I420 shape {}x{}", meta.width, meta.height);
                        break;
                    };
                    if let Err(e) = pub_bus.publish_segments(&pub_topic, &[&ext, &payload], &meta) {
                        tracing::error!("publish failed: {e}");
                        break;
                    }
                    seq += 1;
                }
                Ok(None) => break,
                Err(_elapsed) => {}
            }
        }
    });

    // ── Record side (Recorder role: subscribe topic + write to disk) ────────
    // Note: in this setup the Frames consumed by the Recorder come from a FrameBus subscription.
    // Uses a custom Frames impl (link FrameStream recv is sync — needs an async adapter).
    let (tok_rec, vk_rec) = token(Role::Pusher, "deck-recorder"); // Pusher subscribes the whole pixel tree (video/*) plus vision/*
    let rec_bus = FrameBus::attach("", &tok_rec, &vk_rec).expect("recorder attach");
    let link_stream = rec_bus.subscribe(&topic).expect("subscribe");

    // Async frame bridge: link FrameStream (tokio receiver, async recv) →
    // the deck Recorder Frames interface. The delegate fetches one frame at a time into a VideoFrame.
    // Recorder::record consumes an impl Frames (async next()) —
    // the bridge reuses mediaservo-link FrameStream's as_async directly.
    let mut recorder = Recorder::new(
        &path,
        RecordOptions {
            codec: VideoCodec::H264,
            container: mediaservo_deck::record::Container::Mp4,
            fps: 30,
            keyframe_interval: 30,
        },
    )
    .unwrap_or_else(|e| panic!("recorder: {e}"));
    let stop = recorder.stop_signal();
    let rec_task = tokio::spawn(async move {
        recorder.record(LinkFrames::new(link_stream)).await.expect("record ok");
    });

    // ── Drive 1.5s → stop ──────────────────────────────
    tokio::time::sleep(Duration::from_millis(1800)).await;
    cam.stop();
    pub_stop.store(true, std::sync::atomic::Ordering::SeqCst); // Publish pump exits
    stop.stop(); // Recorder pump exits → flush + trailer

    tokio::time::timeout(Duration::from_secs(10), pub_task)
        .await
        .expect("publisher finishes")
        .expect("publisher panicked");
    tokio::time::timeout(Duration::from_secs(10), rec_task)
        .await
        .expect("recorder finishes")
        .expect("recorder panicked");

    // ── Verify: MP4 complete and valid ─────────────────
    let size = std::fs::metadata(&path).expect("file exists").len();
    assert!(size > 1_000, "mp4 size {size}");

    if std::env::var("DECK_KEEP").is_err() {
        let _ = std::fs::remove_file(&path);
    } else {
        eprintln!("kept: {path:?}");
    }
}

/// Wraps a link FrameStream into deck Frames (async next() adapter).
struct LinkFrames {
    stream: mediaservo_link::FrameStream,
}

impl LinkFrames {
    fn new(stream: mediaservo_link::FrameStream) -> Self {
        Self { stream }
    }
}

impl mediaservo_deck::record::Frames for LinkFrames {
    async fn next(&mut self) -> Option<VideoFrame> {
        let f = self.stream.recv().await?;
        let payload = f.payload_i420().ok()?;
        Some(payload_to_frame(f.meta(), payload))
    }
}
