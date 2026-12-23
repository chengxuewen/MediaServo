//! Multiproc crash-recovery test child: keeps publishing frames to the given topic (default 10fps small frames) until killed.
//!
//! Usage: framebus_pub_loop <topic> [frame_bytes] [fps] [wire_major] [json]
//!   wire_major=1 (default for pixel topics): MSF1 v1 payload, meta.version=1
//!   wire_major=0 (default for `json`): JSON/telemetry fixture, meta.version=0
//!   frame_bytes is derived from 1920x1080 (3110400) when wire_major=1.

use mediaservo_common::path_safe;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

/// Build a v1 frame payload: extension header + plane descriptors + I420 bytes.
fn v1_payload() -> Vec<u8> {
    const W: u32 = 1920;
    const H: u32 = 1080;
    const CW: u32 = W / 2;
    const CH: u32 = H / 2;
    let y = (W * H) as usize;
    let u = (CW * CH) as usize;
    let payload_len = y + u + u;
    let ext_len = 20 + 3 * 16;
    let mut buf = Vec::with_capacity(ext_len + payload_len);
    buf.extend_from_slice(b"MSF1");
    buf.extend_from_slice(&(ext_len as u32).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // flags
    buf.extend_from_slice(&(payload_len as u32).to_le_bytes());
    buf.push(3); // plane_count
    buf.push(1); // wire_minor
    buf.extend_from_slice(&0u16.to_le_bytes()); // reserved
    for (offset, stride, width, height) in
        [(0u32, W, W, H), (y as u32, CW, CW, CH), ((y + u) as u32, CW, CW, CH)]
    {
        buf.extend_from_slice(&offset.to_le_bytes());
        buf.extend_from_slice(&stride.to_le_bytes());
        buf.extend_from_slice(&width.to_le_bytes());
        buf.extend_from_slice(&height.to_le_bytes());
    }
    buf.resize(ext_len + payload_len, 0xAB);
    buf
}

fn main() {
    let args: Vec<String> = path_safe::utf8_args_tail().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let topic = args.first().cloned().unwrap_or_else(|| "video/raw/crash".to_string());
    // json = a telemetry-style publisher (Recorder role, telemetry/* grant, FORMAT_JSON payload).
    let json = args.get(4).map(|v| v == "json").unwrap_or(false);
    let default_wire = if json { 0 } else { 1 };
    let wire: u8 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(default_wire);
    let frame_bytes: usize = if wire == 1 {
        1920 * 1080 * 3 / 2
    } else {
        args.get(1).and_then(|v| v.parse().ok()).unwrap_or(64)
    };
    let (width, height) = if wire == 1 || frame_bytes == 1920 * 1080 * 3 / 2 {
        (1920u32, 1080u32)
    } else {
        (16u32, 16u32)
    };
    let fps: u64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(10);
    let interval = std::time::Duration::from_millis(1000 / fps);

    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let role = if json { Role::Recorder } else { Role::Capture };
    let acl = NodeAcl::for_role(NodeId::new("capture-crash"), role);
    let tok = CapabilityToken::sign(&acl, 3600, &sk).expect("sign token");
    let bus = FrameBus::attach("", &tok, &vk).expect("attach");

    let payload = if json {
        br#"{"kind":"ui-pub","note":"telemetry fixture"}"#.to_vec()
    } else if wire == 1 {
        v1_payload()
    } else {
        vec![0xCDu8; frame_bytes]
    };
    let mut seq = 0u64;
    loop {
        seq += 1;
        let now_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let meta = FrameMeta {
            seq,
            width: if json { 0 } else { width },
            height: if json { 0 } else { height },
            format: if json { FrameMeta::FORMAT_JSON } else { 1 },
            version: wire,
            is_keyframe: seq == 1,
            ts_mono_ns: 0,
            ts_epoch_ns: now_ns,
        };
        bus.publish(&FrameTopic::new(topic.as_str()), &payload, &meta).expect("publish");
        std::thread::sleep(interval);
    }
}
