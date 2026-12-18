//! Numeric display-unit helpers for diag payloads.
//!
//! Raw payload fields stay in canonical base units (`*_bytes`, `bps`, `freq_hz`,
//! percentages). Derived numeric fields carry the same values in fixed
//! human-readable units with the unit encoded in the field name; no strings are
//! emitted so Foxglove Plot/FoxQL remain numeric.

/// Round a finite `f64` to `decimals` decimal places.
pub fn round_to(value: f64, decimals: u32) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let factor = 10f64.powi(decimals as i32);
    (value * factor).round() / factor
}

/// Round to one decimal place (CPU percent, fps).
pub fn round1(value: f64) -> f64 {
    round_to(value, 1)
}

/// Bytes → GiB (IEC 1024^3), 2 decimals.
pub fn bytes_to_gib(bytes: u64) -> f64 {
    round_to(bytes as f64 / (1024.0 * 1024.0 * 1024.0), 2)
}

/// Bytes → MiB (IEC 1024^2), 2 decimals.
pub fn bytes_to_mib(bytes: u64) -> f64 {
    round_to(bytes as f64 / (1024.0 * 1024.0), 2)
}

/// Bits per second → Mbps (SI 1_000_000), 2 decimals.
pub fn bps_to_mbps(bps: f64) -> f64 {
    round_to(bps / 1_000_000.0, 2)
}

/// Hertz → MHz (SI 1_000_000), 2 decimals.
pub fn hz_to_mhz(hz: u64) -> f64 {
    round_to(hz as f64 / 1_000_000.0, 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_base_units_to_fixed_human_numeric_units() {
        assert_eq!(bytes_to_gib(11_871_576_064), 11.06);
        assert_eq!(bytes_to_gib(32_019_509_248), 29.82);
        assert_eq!(bytes_to_mib(15_372_288), 14.66);
        assert_eq!(bps_to_mbps(2_400_000.0), 2.4);
        assert_eq!(hz_to_mhz(930_750_000), 930.75);
        assert_eq!(round1(38.726116), 38.7);
        assert_eq!(round_to(f64::NAN, 2), 0.0);
    }
}
