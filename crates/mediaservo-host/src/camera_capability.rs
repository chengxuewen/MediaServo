//! S5 frame-capacity predicate (camera-chain §2.8).
//!
//! Eligible = memory >= 8 GiB && hardware encoder available && zero-copy bypass ready.
//! The third prerequisite is false for this plan's lifetime (zero-copy bypass is S7 design
//! only), so 1440p/4K are rejected with a readable reason at translate::validate/apply time.

pub const MEMORY_THRESHOLD_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub const CURRENT_FRAME_LIMIT_BYTES: usize = 1920 * 1080 * 3 / 2;

pub fn required_i420_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

/// Pure predicate (unit-tested) — returns readable rejection when above 1080p and not eligible.
pub fn frame_capacity_verdict(
    width: u32,
    height: u32,
    memory_bytes: u64,
    has_hw_encoder: bool,
    zero_copy_ready: bool,
) -> Result<(), String> {
    if width <= 1920 && height <= 1080 {
        return Ok(());
    }
    let required = required_i420_bytes(width, height);
    let mut missing = Vec::new();
    if memory_bytes < MEMORY_THRESHOLD_BYTES {
        missing.push(format!(
            "memory {:.1} GiB < 8 GiB",
            memory_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        ));
    }
    if !has_hw_encoder {
        missing.push("no hardware encoder".to_string());
    }
    if !zero_copy_ready {
        missing.push("zero-copy bypass not ready".to_string());
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "resolution {width}x{height} ({required} bytes) exceeds current limit 1920x1080 ({} bytes); missing: {}",
        CURRENT_FRAME_LIMIT_BYTES,
        missing.join(", ")
    ))
}

pub fn total_memory_bytes() -> u64 {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            if let Some(kb) = rest.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()) {
                return kb * 1024;
            }
        }
    }
    0
}

pub fn has_hardware_encoder() -> bool {
    mediaservo_webrtc::rtp::available_encoder_backends()
        .iter()
        .any(|b| matches!(*b, "hardware" | "nvenc" | "vaapi" | "videotoolbox"))
}

/// Apply-time check (S5: rejection belongs in validate, never per-frame in capturer).
pub fn validate_resolution(width: u32, height: u32) -> Result<(), String> {
    // S7 zero-copy bypass is design-only this plan: third prerequisite is always false.
    frame_capacity_verdict(width, height, total_memory_bytes(), has_hardware_encoder(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicate_rejects_1440p_and_4k_with_missing_prerequisite() {
        let gi = 1024 * 1024 * 1024;
        // 1) memory below threshold
        let err = frame_capacity_verdict(2560, 1440, 4 * gi, true, true).unwrap_err();
        assert!(err.contains("memory") && err.contains("2560x1440"), "{err}");
        // 2) no hardware encoder
        let err = frame_capacity_verdict(2560, 1440, 16 * gi, false, true).unwrap_err();
        assert!(err.contains("hardware encoder"), "{err}");
        // 3) zero-copy bypass not ready (always false this plan)
        let err = frame_capacity_verdict(3840, 2160, 16 * gi, true, false).unwrap_err();
        assert!(err.contains("zero-copy"), "{err}");
        assert!(err.contains("3840x2160"), "{err}");
        // 1080p stays allowed regardless of the prerequisites
        assert!(frame_capacity_verdict(1920, 1080, 0, false, false).is_ok());
    }
}
