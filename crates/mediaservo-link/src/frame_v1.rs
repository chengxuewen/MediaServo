//! v1 frame extension (wire major 1).
//!
//! Layout (little-endian):
//! ```text
//! [0..36)   FrameMeta (version = wire major = 1)
//! [36..40)  magic "MSF1"
//! [40..44)  ext_len (bytes from [36] to payload start)
//! [44..48)  flags
//! [48..52)  payload_len
//! [52]      plane_count (<= 3)
//! [53]      wire_minor
//! [54..56)  reserved (must be 0)
//! [56..)    PlaneDesc[plane_count] (16B each: offset, stride, width, height)
//!           TLV[] (tag u16, len u16, value, 4-byte aligned)
//! payload at 36 + ext_len
//! ```
//!
//! The parser validates every length/offset before slicing. Invalid frames are rejected as a whole
//! (PLAN §1.9.7, ruling 8): never partially parse, never read out of bounds.

use crate::error::LinkError;
use crate::frame::FrameMeta;

/// v1 magic.
pub const MAGIC: [u8; 4] = *b"MSF1";
/// Fixed extension header length after the 36B meta.
pub const EXT_FIXED_LEN: usize = 20;
/// One plane descriptor.
pub const PLANE_DESC_LEN: usize = 16;
/// I420/NV12/RGBA use at most 3 planes.
pub const MAX_PLANES: usize = 3;
/// TLV header (tag u16 + len u16).
pub const TLV_HEADER_LEN: usize = 4;
/// Highest MSF1 wire minor this SDK understands.
pub const CURRENT_WIRE_MINOR: u8 = 1;
/// flags bit0: an extension in this frame is required for correct parsing.
pub const FLAG_REQUIRED_EXTENSION: u32 = 1 << 0;
/// All other flags bits are reserved and must stay zero.
pub const FLAG_RESERVED_MASK: u32 = !FLAG_REQUIRED_EXTENSION;

/// MSF1 TLV tags (inherited from framebus-wire-v1 ruling 12).
pub const TLV_SESSION_ID: u16 = 1;
pub const TLV_COLORSPACE: u16 = 2;
pub const TLV_QUANTIZATION: u16 = 3;
pub const TLV_TRANSFER: u16 = 4;
pub const TLV_ROTATION: u16 = 0x10;
pub const TLV_FLIP: u16 = 0x11;

/// Maximum extension header size when session/colorspace/quantization/transfer TLVs are emitted:
/// four TLVs (8-byte u64 value and three 1-byte values, each 4-byte aligned).
pub const PACKED_I420_MSF1_EXT_LEN: usize = PACKED_I420_EXT_LEN + 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneDesc {
    pub offset: u32,
    pub stride: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tlv<'a> {
    pub tag: u16,
    pub value: &'a [u8],
}

#[derive(Debug)]
pub struct FrameExtV1<'a> {
    pub meta: FrameMeta,
    pub wire_minor: u8,
    pub flags: u32,
    pub planes: Vec<PlaneDesc>,
    pub tlvs: Vec<Tlv<'a>>,
    pub payload: &'a [u8],
}

/// v1 extension header + 3 plane descriptors for a packed I420 payload
/// (Y stride = width, U/V stride = width/2, contiguous). `None` = odd dimensions or a
/// payload length that is not exactly `w*h*3/2`; the caller must not publish v1 then.
pub const PACKED_I420_EXT_LEN: usize = EXT_FIXED_LEN + MAX_PLANES * PLANE_DESC_LEN;

/// S3 zero-allocation variant: write the v1 extension into a caller stack buffer.
pub fn write_packed_i420_ext(
    width: u32,
    height: u32,
    payload_len: usize,
    out: &mut [u8; PACKED_I420_EXT_LEN],
) -> Option<()> {
    if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return None;
    }
    let y = (width as usize).checked_mul(height as usize)?;
    let c = (width as usize / 2).checked_mul(height as usize / 2)?;
    if payload_len != y + 2 * c {
        return None;
    }
    let mut pos = 0usize;
    let mut put = |bytes: &[u8]| {
        out[pos..pos + bytes.len()].copy_from_slice(bytes);
        pos += bytes.len();
    };
    put(&MAGIC);
    put(&(PACKED_I420_EXT_LEN as u32).to_le_bytes());
    put(&0u32.to_le_bytes()); // flags
    put(&(payload_len as u32).to_le_bytes());
    put(&[3u8]); // plane_count
    put(&[CURRENT_WIRE_MINOR]); // wire_minor
    put(&0u16.to_le_bytes()); // reserved
    let planes = [
        (0usize, width, width, height),
        (y, width / 2, width / 2, height / 2),
        (y + c, width / 2, width / 2, height / 2),
    ];
    for (offset, stride, w, h) in planes {
        put(&(offset as u32).to_le_bytes());
        put(&stride.to_le_bytes());
        put(&w.to_le_bytes());
        put(&h.to_le_bytes());
    }
    Some(())
}

pub fn ext_for_packed_i420(width: u32, height: u32, payload_len: usize) -> Option<Vec<u8>> {
    let mut out = [0u8; PACKED_I420_EXT_LEN];
    write_packed_i420_ext(width, height, payload_len, &mut out)?;
    Some(out.to_vec())
}

/// Write the canonical MSF1 I420 extension with session_id + colorspace/quantization/transfer TLVs.
/// Returns the number of bytes written into `out` (<= [`PACKED_I420_MSF1_EXT_LEN`]).
#[allow(clippy::too_many_arguments)]
pub fn write_packed_i420_msf1_ext(
    width: u32,
    height: u32,
    payload_len: usize,
    session_id: u64,
    colorspace: u8,
    quantization: u8,
    transfer: u8,
    out: &mut [u8; PACKED_I420_MSF1_EXT_LEN],
) -> Option<usize> {
    if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return None;
    }
    let y = (width as usize).checked_mul(height as usize)?;
    let c = (width as usize / 2).checked_mul(height as usize / 2)?;
    if payload_len != y + 2 * c {
        return None;
    }
    let mut pos = 0usize;
    let mut put = |bytes: &[u8]| {
        out[pos..pos + bytes.len()].copy_from_slice(bytes);
        pos += bytes.len();
    };
    put(&MAGIC);
    let ext_len = PACKED_I420_EXT_LEN + 12 + 8 + 8 + 8;
    put(&(ext_len as u32).to_le_bytes());
    put(&0u32.to_le_bytes()); // flags
    put(&(payload_len as u32).to_le_bytes());
    put(&[3u8]);
    put(&[CURRENT_WIRE_MINOR]);
    put(&0u16.to_le_bytes());
    let planes = [
        (0usize, width, width, height),
        (y, width / 2, width / 2, height / 2),
        (y + c, width / 2, width / 2, height / 2),
    ];
    for (offset, stride, w, h) in planes {
        put(&(offset as u32).to_le_bytes());
        put(&stride.to_le_bytes());
        put(&w.to_le_bytes());
        put(&h.to_le_bytes());
    }
    let mut put_tlv = |tag: u16, value: &[u8]| {
        put(&tag.to_le_bytes());
        put(&(value.len() as u16).to_le_bytes());
        put(value);
        let pad = (4 - (value.len() % 4)) % 4;
        for _ in 0..pad {
            put(&[0u8]);
        }
    };
    put_tlv(TLV_SESSION_ID, &session_id.to_le_bytes());
    put_tlv(TLV_COLORSPACE, &[colorspace]);
    put_tlv(TLV_QUANTIZATION, &[quantization]);
    put_tlv(TLV_TRANSFER, &[transfer]);
    debug_assert_eq!(pos, ext_len);
    Some(pos)
}
/// Validate a v1 extension slice (after the 36B FrameMeta prefix) and return the tight
/// packed-I420 payload zero-copy. Rejects non-canonical planes/lengths; no heap allocation
/// on the consumer hot path.
pub fn packed_i420_payload(meta: FrameMeta, extra: &[u8]) -> Result<&[u8], LinkError> {
    let err = |m: String| LinkError::Bus(format!("frame v1: {m}"));
    if meta.version != 1 {
        return Err(err(format!("wire major {} is not v1", meta.version)));
    }
    if meta.format != 1 {
        return Err(err(format!(
            "unsupported pixel format {} (this round accepts I420/format=1 only)",
            meta.format
        )));
    }
    if extra.len() < EXT_FIXED_LEN {
        return Err(err(format!("too short: {} < {EXT_FIXED_LEN}", extra.len())));
    }
    if extra[0..4] != MAGIC {
        return Err(err("bad magic".into()));
    }
    let ext_len = u32::from_le_bytes(extra[4..8].try_into().expect("4 bytes")) as usize;
    let flags = u32::from_le_bytes(extra[8..12].try_into().expect("4 bytes"));
    let payload_len = u32::from_le_bytes(extra[12..16].try_into().expect("4 bytes")) as usize;
    let plane_count = extra[16] as usize;
    let wire_minor = extra[17];
    let reserved = u16::from_le_bytes(extra[18..20].try_into().expect("2 bytes"));
    if reserved != 0 {
        return Err(err(format!("reserved must be 0, got {reserved}")));
    }
    if flags & FLAG_RESERVED_MASK != 0 {
        return Err(LinkError::UnsupportedFlags { flags });
    }
    if wire_minor > CURRENT_WIRE_MINOR && flags & FLAG_REQUIRED_EXTENSION != 0 {
        return Err(LinkError::UnsupportedMinor { minor: wire_minor, max: CURRENT_WIRE_MINOR });
    }
    if plane_count != MAX_PLANES {
        return Err(err(format!("packed I420 requires {MAX_PLANES} planes, got {plane_count}")));
    }
    if ext_len < PACKED_I420_EXT_LEN || !ext_len.is_multiple_of(4) {
        return Err(err(format!("bad ext_len {ext_len}")));
    }
    if ext_len > extra.len() {
        return Err(err(format!("ext_len {ext_len} > ext bytes {}", extra.len())));
    }
    if payload_len != extra.len() - ext_len {
        return Err(err(format!("payload_len {payload_len} != actual {}", extra.len() - ext_len)));
    }
    if meta.width == 0
        || meta.height == 0
        || !meta.width.is_multiple_of(2)
        || !meta.height.is_multiple_of(2)
    {
        return Err(err(format!("bad packed I420 dimensions {}x{}", meta.width, meta.height)));
    }
    let w = meta.width as usize;
    let h = meta.height as usize;
    let y = w.checked_mul(h).ok_or_else(|| err("packed I420 size overflow".into()))?;
    let c = (w / 2).checked_mul(h / 2).ok_or_else(|| err("packed I420 chroma overflow".into()))?;
    if payload_len != y + 2 * c {
        return Err(err(format!("packed I420 payload_len {payload_len} != {y}+2*{c}")));
    }
    let expected = [(0usize, w, w, h), (y, w / 2, w / 2, h / 2), (y + c, w / 2, w / 2, h / 2)];
    for (i, (offset, stride, pw, ph)) in expected.iter().enumerate() {
        let p = EXT_FIXED_LEN + i * PLANE_DESC_LEN;
        let actual_offset =
            u32::from_le_bytes(extra[p..p + 4].try_into().expect("4 bytes")) as usize;
        let actual_stride = u32::from_le_bytes(extra[p + 4..p + 8].try_into().expect("4 bytes"));
        let actual_width = u32::from_le_bytes(extra[p + 8..p + 12].try_into().expect("4 bytes"));
        let actual_height = u32::from_le_bytes(extra[p + 12..p + 16].try_into().expect("4 bytes"));
        if actual_offset != *offset
            || actual_stride as usize != *stride
            || actual_width as usize != *pw
            || actual_height as usize != *ph
        {
            return Err(err(format!("plane {i} is not canonical packed I420")));
        }
    }
    let mut pos = EXT_FIXED_LEN + plane_count * PLANE_DESC_LEN;
    while pos < ext_len {
        if pos + TLV_HEADER_LEN > ext_len {
            return Err(err(format!("truncated TLV header at {pos}")));
        }
        let tag = u16::from_le_bytes(extra[pos..pos + 2].try_into().expect("2 bytes"));
        let len = u16::from_le_bytes(extra[pos + 2..pos + 4].try_into().expect("2 bytes")) as usize;
        pos += TLV_HEADER_LEN;
        if pos + len > ext_len {
            return Err(err(format!("TLV {tag} len {len} overflows ext_len {ext_len}")));
        }
        pos += len;
        let pad = (4 - (len % 4)) % 4;
        if pos + pad > ext_len {
            return Err(err(format!("TLV {tag} padding overflows ext_len {ext_len}")));
        }
        pos += pad;
    }
    Ok(&extra[ext_len..])
}

impl<'a> FrameExtV1<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, LinkError> {
        let err = |m: String| LinkError::Bus(format!("frame v1: {m}"));

        if data.len() < FrameMeta::WIRE_LEN + EXT_FIXED_LEN {
            return Err(err(format!(
                "too short: {} < {}",
                data.len(),
                FrameMeta::WIRE_LEN + EXT_FIXED_LEN
            )));
        }
        let meta = FrameMeta::decode(&data[..FrameMeta::WIRE_LEN])?;
        if meta.version != 1 {
            return Err(err(format!("wire major {} is not v1", meta.version)));
        }
        if meta.format != 1 {
            return Err(err(format!(
                "unsupported pixel format {} (this round accepts I420/format=1 only)",
                meta.format
            )));
        }

        let ext = &data[FrameMeta::WIRE_LEN..];
        if ext[0..4] != MAGIC {
            return Err(err("bad magic".into()));
        }
        let ext_len = u32::from_le_bytes(ext[4..8].try_into().expect("4 bytes")) as usize;
        let flags = u32::from_le_bytes(ext[8..12].try_into().expect("4 bytes"));
        let payload_len = u32::from_le_bytes(ext[12..16].try_into().expect("4 bytes")) as usize;
        let plane_count = ext[16] as usize;
        let wire_minor = ext[17];
        let reserved = u16::from_le_bytes(ext[18..20].try_into().expect("2 bytes"));

        if reserved != 0 {
            return Err(err(format!("reserved must be 0, got {reserved}")));
        }
        if flags & FLAG_RESERVED_MASK != 0 {
            return Err(LinkError::UnsupportedFlags { flags });
        }
        if wire_minor > CURRENT_WIRE_MINOR && flags & FLAG_REQUIRED_EXTENSION != 0 {
            return Err(LinkError::UnsupportedMinor { minor: wire_minor, max: CURRENT_WIRE_MINOR });
        }
        if plane_count > MAX_PLANES {
            return Err(err(format!("plane_count {plane_count} > {MAX_PLANES}")));
        }
        if ext_len < EXT_FIXED_LEN || !ext_len.is_multiple_of(4) {
            return Err(err(format!("bad ext_len {ext_len}")));
        }
        if ext_len > ext.len() {
            return Err(err(format!("ext_len {ext_len} > ext bytes {}", ext.len())));
        }
        if payload_len != ext.len() - ext_len {
            return Err(err(format!(
                "payload_len {payload_len} != actual {}",
                ext.len() - ext_len
            )));
        }

        let planes_end = EXT_FIXED_LEN + plane_count * PLANE_DESC_LEN;
        if planes_end > ext_len {
            return Err(err(format!("planes end {planes_end} > ext_len {ext_len}")));
        }
        let mut planes = Vec::with_capacity(plane_count);
        for i in 0..plane_count {
            let p = EXT_FIXED_LEN + i * PLANE_DESC_LEN;
            let plane = PlaneDesc {
                offset: u32::from_le_bytes(ext[p..p + 4].try_into().expect("4 bytes")),
                stride: u32::from_le_bytes(ext[p + 4..p + 8].try_into().expect("4 bytes")),
                width: u32::from_le_bytes(ext[p + 8..p + 12].try_into().expect("4 bytes")),
                height: u32::from_le_bytes(ext[p + 12..p + 16].try_into().expect("4 bytes")),
            };
            if plane.stride < plane.width {
                return Err(err(format!(
                    "plane {i}: stride {} < width {}",
                    plane.stride, plane.width
                )));
            }
            let end = (plane.offset as usize)
                .checked_add(
                    (plane.stride as usize)
                        .checked_mul(plane.height as usize)
                        .ok_or_else(|| err(format!("plane {i}: stride*height overflow")))?,
                )
                .ok_or_else(|| err(format!("plane {i}: offset+size overflow")))?;
            if end > payload_len {
                return Err(err(format!("plane {i}: end {end} > payload_len {payload_len}")));
            }
            planes.push(plane);
        }

        let mut tlvs = Vec::new();
        let mut pos = planes_end;
        while pos < ext_len {
            if pos + TLV_HEADER_LEN > ext_len {
                return Err(err(format!("truncated TLV header at {pos}")));
            }
            let tag = u16::from_le_bytes(ext[pos..pos + 2].try_into().expect("2 bytes"));
            let len =
                u16::from_le_bytes(ext[pos + 2..pos + 4].try_into().expect("2 bytes")) as usize;
            pos += TLV_HEADER_LEN;
            if pos + len > ext_len {
                return Err(err(format!("TLV {tag} len {len} overflows ext_len {ext_len}")));
            }
            let value = &ext[pos..pos + len];
            tlvs.push(Tlv { tag, value });
            pos += len;
            let pad = (4 - (len % 4)) % 4;
            if pos + pad > ext_len {
                return Err(err(format!("TLV {tag} padding overflows ext_len {ext_len}")));
            }
            pos += pad;
        }

        let payload = &ext[ext_len..];
        debug_assert_eq!(payload.len(), payload_len);
        Ok(Self { meta, wire_minor, flags, planes, tlvs, payload })
    }

    /// First TLV with the given tag (unknown tags are skipped by the parser and kept for inspection).
    pub fn tlv(&self, tag: u16) -> Option<&'a [u8]> {
        self.tlvs.iter().find(|t| t.tag == tag).map(|t| t.value)
    }

    pub fn session_id(&self) -> Option<u64> {
        let v = self.tlv(TLV_SESSION_ID)?;
        let bytes: [u8; 8] = v.try_into().ok()?;
        Some(u64::from_le_bytes(bytes))
    }

    pub fn colorspace(&self) -> Option<u8> {
        self.tlv(TLV_COLORSPACE).and_then(|v| v.first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    fn i420_payload() -> Vec<u8> {
        // 4x2 I420: Y 8B, U 2B, V 2B.
        vec![0x11; 8].into_iter().chain(vec![0x22; 2]).chain(vec![0x33; 2]).collect()
    }

    fn build_v1(planes: &[PlaneDesc], tlvs: &[(u16, &[u8])], minor: u8) -> Vec<u8> {
        let mut ext = Vec::new();
        ext.extend_from_slice(&MAGIC);
        let mut tlv_bytes = Vec::new();
        for (tag, value) in tlvs {
            tlv_bytes.extend_from_slice(&tag.to_le_bytes());
            tlv_bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
            tlv_bytes.extend_from_slice(value);
            while !tlv_bytes.len().is_multiple_of(4) {
                tlv_bytes.push(0);
            }
        }
        let ext_len = EXT_FIXED_LEN + planes.len() * PLANE_DESC_LEN + tlv_bytes.len();
        push_u32(&mut ext, ext_len as u32);
        push_u32(&mut ext, 0); // flags
        let payload = i420_payload();
        push_u32(&mut ext, payload.len() as u32);
        ext.push(planes.len() as u8);
        ext.push(minor);
        ext.extend_from_slice(&0u16.to_le_bytes());
        for p in planes {
            push_u32(&mut ext, p.offset);
            push_u32(&mut ext, p.stride);
            push_u32(&mut ext, p.width);
            push_u32(&mut ext, p.height);
        }
        ext.extend_from_slice(&tlv_bytes);
        ext.extend_from_slice(&payload);

        let mut data =
            FrameMeta { seq: 7, width: 4, height: 2, format: 1, version: 1, ..Default::default() }
                .encode()
                .to_vec();
        data.extend_from_slice(&ext);
        data
    }

    fn i420_planes() -> Vec<PlaneDesc> {
        vec![
            PlaneDesc { offset: 0, stride: 4, width: 4, height: 2 },
            PlaneDesc { offset: 8, stride: 2, width: 2, height: 1 },
            PlaneDesc { offset: 10, stride: 2, width: 2, height: 1 },
        ]
    }

    #[test]
    fn parses_valid_i420() {
        let data = build_v1(&i420_planes(), &[], 0);
        let f = FrameExtV1::parse(&data).expect("valid v1");
        assert_eq!(f.meta.version, 1);
        assert_eq!(f.meta.seq, 7);
        assert_eq!(f.planes.len(), 3);
        assert_eq!(f.payload.len(), 12);
        assert_eq!(f.payload[0], 0x11);
        assert_eq!(f.wire_minor, 0);
        assert!(f.tlvs.is_empty());
    }

    #[test]
    fn parses_unknown_tlv_and_keeps_it() {
        let data = build_v1(&i420_planes(), &[(0x0001, &[2])], 1);
        let f = FrameExtV1::parse(&data).expect("valid v1");
        assert_eq!(f.wire_minor, 1);
        assert_eq!(f.tlv(0x0001), Some(&[2u8][..]));
        assert_eq!(f.tlv(0xFFFF), None);
    }

    #[test]
    fn rejects_bad_magic() {
        let mut data = build_v1(&i420_planes(), &[], 0);
        data[36] = b'X';
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_wrong_major() {
        let mut data = build_v1(&i420_planes(), &[], 0);
        data[17] = 2;
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_bad_ext_len() {
        let mut data = build_v1(&i420_planes(), &[], 0);
        data[40..44].copy_from_slice(&3u32.to_le_bytes());
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_payload_len_mismatch() {
        let mut data = build_v1(&i420_planes(), &[], 0);
        let bad = (data.len() - 36 - 68 + 1) as u32;
        data[48..52].copy_from_slice(&bad.to_le_bytes());
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_plane_out_of_bounds() {
        let mut planes = i420_planes();
        planes[2].offset = 11; // 11 + 2*1 = 13 > payload_len 12
        let data = build_v1(&planes, &[], 0);
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_too_many_planes() {
        let mut data = build_v1(&i420_planes(), &[], 0);
        data[52] = 4;
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn rejects_tlv_overflow() {
        let mut data = build_v1(&i420_planes(), &[(1, &[2, 3])], 0);
        // TLV starts at 36 + 20 + 3*16 = 104; set len to 0xFFFF.
        let tlv = 36 + EXT_FIXED_LEN + 3 * PLANE_DESC_LEN;
        data[tlv + 2..tlv + 4].copy_from_slice(&0xFFFFu16.to_le_bytes());
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn fuzz_parser_never_panics() {
        // Deterministic coverage of truncation/length mutations; a panic fails the test.
        let valid = build_v1(&i420_planes(), &[(1, &[2])], 1);
        let mut state = 0x1234_5678u32;
        for _ in 0..2000 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let len = (state as usize) % 256;
            let mut data = vec![0u8; len];
            for b in &mut data {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                *b = (state >> 24) as u8;
            }
            let _ = FrameExtV1::parse(&data);
        }
        for cut in 0..valid.len() {
            let _ = FrameExtV1::parse(&valid[..cut]);
        }
    }

    #[test]
    fn packed_i420_ext_roundtrips_through_parser() {
        let payload = i420_payload();
        let ext = ext_for_packed_i420(4, 2, payload.len()).expect("packed ext");
        assert_eq!(ext.len(), EXT_FIXED_LEN + 3 * PLANE_DESC_LEN);
        let mut data =
            FrameMeta { width: 4, height: 2, format: 1, version: 1, ..Default::default() }
                .encode()
                .to_vec();
        data.extend_from_slice(&ext);
        data.extend_from_slice(&payload);
        let parsed = FrameExtV1::parse(&data).expect("parse");
        assert_eq!(parsed.planes.len(), 3);
        assert_eq!(parsed.planes[0].stride, 4);
        assert_eq!(parsed.planes[1].offset, 8);
        assert_eq!(parsed.payload, &payload[..]);
    }

    #[test]
    fn packed_ext_rejects_odd_or_truncated_shapes() {
        assert!(ext_for_packed_i420(3, 2, 9).is_none(), "odd width");
        assert!(ext_for_packed_i420(4, 2, 11).is_none(), "payload != w*h*3/2");
        assert!(ext_for_packed_i420(0, 2, 0).is_none(), "zero width");
    }

    #[test]
    fn packed_i420_payload_matches_and_rejects_corruption() {
        let payload = i420_payload();
        let ext = ext_for_packed_i420(4, 2, payload.len()).expect("packed ext");
        let meta = FrameMeta { width: 4, height: 2, format: 1, version: 1, ..Default::default() };
        let mut extra = ext.clone();
        extra.extend_from_slice(&payload);
        assert_eq!(packed_i420_payload(meta, &extra).unwrap(), payload.as_slice());
        let mut bad_magic = extra.clone();
        bad_magic[0] = b'X';
        assert!(packed_i420_payload(meta, &bad_magic).is_err());
        let mut bad_len = extra.clone();
        bad_len.push(0);
        assert!(packed_i420_payload(meta, &bad_len).is_err());
        let mut bad_plane = extra.clone();
        bad_plane[EXT_FIXED_LEN + 4] ^= 0xff;
        assert!(packed_i420_payload(meta, &bad_plane).is_err());
        let mut bad_meta = meta;
        bad_meta.version = 0;
        assert!(packed_i420_payload(bad_meta, &extra).is_err());
        assert!(packed_i420_payload(meta, &extra[..EXT_FIXED_LEN - 1]).is_err());
    }
    #[test]
    fn minor_and_flags_contract() {
        let payload = i420_payload();
        let ext = ext_for_packed_i420(4, 2, payload.len()).unwrap();
        let meta = FrameMeta { width: 4, height: 2, format: 1, version: 1, ..Default::default() };
        let mut base = meta.encode().to_vec();
        base.extend_from_slice(&ext);
        base.extend_from_slice(&payload);
        for minor in [0u8, 1] {
            let mut data = base.clone();
            data[36 + 17] = minor;
            assert!(FrameExtV1::parse(&data).is_ok(), "minor {minor} must parse");
        }
        // Newer minor with REQUIRED_EXTENSION=0 is skippable.
        let mut data = base.clone();
        data[36 + 17] = 2;
        assert!(FrameExtV1::parse(&data).is_ok());
        // Newer minor with REQUIRED_EXTENSION=1 must be rejected.
        data[36 + 8..36 + 12].copy_from_slice(&FLAG_REQUIRED_EXTENSION.to_le_bytes());
        assert!(matches!(
            FrameExtV1::parse(&data),
            Err(LinkError::UnsupportedMinor { minor: 2, .. })
        ));
        // Reserved flag bit rejected.
        let mut data = base.clone();
        data[36 + 8..36 + 12].copy_from_slice(&2u32.to_le_bytes());
        assert!(matches!(FrameExtV1::parse(&data), Err(LinkError::UnsupportedFlags { .. })));
        let mut data = base.clone();
        data[36 + 17] = 255;
        assert!(FrameExtV1::parse(&data).is_ok());
        // Non-I420 format rejected.
        let mut data = base.clone();
        data[16] = 2;
        assert!(FrameExtV1::parse(&data).is_err());
    }

    #[test]
    fn packed_msf1_ext_writes_typed_tlvs() {
        let payload = i420_payload();
        let mut ext = [0u8; PACKED_I420_MSF1_EXT_LEN];
        let n = write_packed_i420_msf1_ext(
            4,
            2,
            payload.len(),
            0x0102_0304_0506_0708,
            1,
            2,
            3,
            &mut ext,
        )
        .expect("msf1 ext");
        let mut data =
            FrameMeta { width: 4, height: 2, format: 1, version: 1, ..Default::default() }
                .encode()
                .to_vec();
        data.extend_from_slice(&ext[..n]);
        data.extend_from_slice(&payload);
        let parsed = FrameExtV1::parse(&data).expect("parse");
        assert_eq!(parsed.session_id(), Some(0x0102_0304_0506_0708));
        assert_eq!(parsed.colorspace(), Some(1));
        assert_eq!(parsed.tlv(TLV_QUANTIZATION), Some(&[2u8][..]));
        assert_eq!(parsed.tlv(TLV_TRANSFER), Some(&[3u8][..]));
        assert_eq!(parsed.wire_minor, CURRENT_WIRE_MINOR);
    }
}
