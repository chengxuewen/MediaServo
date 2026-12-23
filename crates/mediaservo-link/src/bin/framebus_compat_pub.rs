//! Compatibility-matrix publisher fixture (PLAN §1.10). Publishes frames of a chosen wire shape
//! so `scripts/e2e-link-compat.sh` can drive old/new consumers without the capturer.
//!
//! Usage: framebus_compat_pub <mode> <topic> [fps]
//!   v1            canonical MSF1 v1 (wire_minor=1) + packed I420
//!   v1-tlv        v1 + unknown TLV tag 0x00FF (consumer must skip it)
//!   v1-minor2     v1 with wire_minor=2 and flags=0 (skippable)
//!   v1-required2  v1 with wire_minor=2 and REQUIRED_EXTENSION flag (consumer must reject)
//!   v1-truncated  header says payload_len=full, actual payload is short (consumer must reject)
//!   v0            legacy pixel v0 (publisher must reject with VersionMismatch)
//!   dual          legacy alias `video/raw/v1/<id>` (must be rejected/absent)
//!   v2            legacy unknown pixel major (must be rejected)
//!
//! Frames are 16x16 I420 (384 bytes); default 20 fps.

use mediaservo_common::path_safe;
use mediaservo_link::frame_v1::{EXT_FIXED_LEN, MAGIC, PLANE_DESC_LEN};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

const W: u32 = 16;
const H: u32 = 16;
const I420_LEN: usize = (W * H * 3 / 2) as usize;

fn push_plane(buf: &mut Vec<u8>, offset: u32, stride: u32, w: u32, h: u32) {
    for value in [offset, stride, w, h] {
        buf.extend_from_slice(&value.to_le_bytes());
    }
}

/// MSF1 extension for packed I420, optionally with one unknown TLV and a custom minor.
fn v1_ext(minor: u8, tlv: bool) -> Vec<u8> {
    let planes = 3 * PLANE_DESC_LEN;
    let tlv_len = if tlv { 8 } else { 0 }; // tag+len+2 bytes value + 2 pad
    let ext_len = EXT_FIXED_LEN + planes + tlv_len;
    let mut ext = Vec::with_capacity(ext_len);
    ext.extend_from_slice(&MAGIC);
    ext.extend_from_slice(&(ext_len as u32).to_le_bytes());
    ext.extend_from_slice(&0u32.to_le_bytes());
    ext.extend_from_slice(&(I420_LEN as u32).to_le_bytes());
    ext.push(3);
    ext.push(minor);
    ext.extend_from_slice(&0u16.to_le_bytes());
    push_plane(&mut ext, 0, W, W, H);
    push_plane(&mut ext, W * H, W / 2, W / 2, H / 2);
    push_plane(&mut ext, W * H * 5 / 4, W / 2, W / 2, H / 2);
    if tlv {
        ext.extend_from_slice(&0x00FFu16.to_le_bytes());
        ext.extend_from_slice(&3u16.to_le_bytes());
        ext.extend_from_slice(&[1, 2, 3, 0]); // 4-byte aligned block: 4 + 3 + 1 pad
    }
    assert_eq!(ext.len(), ext_len);
    ext
}

fn payload(ext: &[u8], video: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(ext.len() + video);
    out.extend_from_slice(ext);
    out.extend_from_slice(&vec![0x5Au8; video]);
    out
}

fn main() {
    let args: Vec<String> = path_safe::utf8_args_tail().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let mode = args.first().cloned().unwrap_or_else(|| "v0".into());
    let topic = args.get(1).cloned().unwrap_or_else(|| "video/raw/compat".into());
    let fps: u64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(20);
    let interval = std::time::Duration::from_millis(1000 / fps.max(1));

    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new("compat-pub"), Role::Capture);
    let tok = CapabilityToken::sign(&acl, 3600, &sk).expect("sign token");
    let bus = FrameBus::attach("", &tok, &vk).expect("attach");
    let base = FrameTopic::new(topic.clone());

    let mut seq = 0u64;
    loop {
        seq += 1;
        let v0_meta = FrameMeta {
            seq,
            width: W,
            height: H,
            format: 1,
            version: 0,
            is_keyframe: seq == 1,
            ts_mono_ns: 0,
            ts_epoch_ns: now_ns(),
        };
        let mut meta = v0_meta;
        match mode.as_str() {
            "v0" => {
                if let Err(e) = bus.publish(&base, &vec![0x5Au8; I420_LEN], &v0_meta) {
                    println!("REJECTED v0: {e}");
                    return;
                }
            }
            "v1" | "v1-tlv" | "v1-minor2" | "v1-required2" | "v1-truncated" => {
                let tlv = matches!(mode.as_str(), "v1-tlv" | "v1-minor2" | "v1-required2");
                let minor = match mode.as_str() {
                    "v1-minor2" | "v1-required2" => 2,
                    _ => 1,
                };
                let flags = if mode == "v1-required2" { 1u32 } else { 0 };
                let mut ext = v1_ext(minor, tlv);
                ext[8..12].copy_from_slice(&flags.to_le_bytes());
                let mut data = payload(&ext, I420_LEN);
                if mode == "v1-truncated" {
                    data.truncate(ext.len() + I420_LEN / 2); // header still says full payload_len
                }
                meta.version = 1;
                bus.publish(&base, &data, &meta).expect("publish v1");
            }
            "dual" => {
                // Old alias no longer exists in the catalog: publishing must fail.
                let alias = FrameTopic::new(format!(
                    "video/raw/v1/{}",
                    topic.rsplit('/').next().unwrap_or("compat")
                ));
                meta.version = 1;
                match bus.publish(&alias, &vec![0x5Au8; I420_LEN], &meta) {
                    Ok(()) => panic!("legacy v1 alias must not be publishable"),
                    Err(e) => {
                        println!("REJECTED dual: {e}");
                        return;
                    }
                }
            }
            "v2" => {
                meta.version = 2;
                meta.format = 4; // opaque to v1 consumers
                if let Err(e) = bus.publish(&base, &[0xEEu8; 32], &meta) {
                    println!("REJECTED v2: {e}");
                    return;
                }
            }
            other => {
                eprintln!("unknown mode {other}");
                std::process::exit(2);
            }
        }
        std::thread::sleep(interval);
    }
}

fn now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}
