/*
 * FrameMeta v1 extension parser (reference implementation, C99/C++ compatible).
 *
 * The 36B FrameMeta prefix is frozen for every wire major; v1 keeps it and appends an extension
 * immediately after the prefix. On the wire the subscriber receives the prefix split from the
 * payload (meta fields + payload bytes), so this parser takes the extension bytes only:
 *
 *   [0..4)   magic "MSF1"
 *   [4..8)   ext_len      bytes from here to the video payload (>= 20, multiple of 4)
 *   [8..12)  flags
 *   [12..16) payload_len  must equal (len - ext_len)
 *   [16]     plane_count  <= 3
 *   [17]     wire_minor
 *   [18..20) reserved     must be 0
 *   [20..)   PlaneDesc[plane_count] (16B each: offset, stride, width, height), then TLV[]
 *            (tag u16, len u16, value, padded to 4 bytes)
 *   payload at ext_len
 *
 * Every length/offset is validated before use; an invalid frame is rejected as a whole (PLAN
 * ruling 8: drop the frame, keep the stream). Unknown TLV tags are skipped, never an error.
 */
#ifndef MEDIASERVO_EXAMPLES_FRAME_V1_H
#define MEDIASERVO_EXAMPLES_FRAME_V1_H

#include <stddef.h>
#include <stdint.h>

#define MSF1_EXT_FIXED_LEN 20u
#define MSF1_PLANE_DESC_LEN 16u
#define MSF1_MAX_PLANES 3u
#define MSF1_TLV_HEADER_LEN 4u
#define MSF1_CURRENT_WIRE_MINOR 1u
#define MSF1_FLAG_REQUIRED_EXTENSION 1u
#define MSF1_FLAG_RESERVED_MASK (~MSF1_FLAG_REQUIRED_EXTENSION)

typedef struct {
    uint32_t offset;
    uint32_t stride;
    uint32_t width;
    uint32_t height;
} msf1_plane_t;

typedef struct {
    uint8_t wire_minor;
    uint32_t flags;
    uint32_t payload_len;
    uint8_t plane_count;
    uint32_t ext_len;
    msf1_plane_t planes[MSF1_MAX_PLANES];
    const uint8_t* payload; /* points inside the input extension buffer */
    uint32_t tlv_pos;       /* first TLV offset, for msf1_tlv_next() */
} msf1_ext_t;

typedef struct {
    uint16_t tag;
    uint16_t len;
    const uint8_t* value; /* points inside the input extension buffer */
} msf1_tlv_t;

static inline uint16_t msf1_u16(const uint8_t* p) {
    return (uint16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8));
}

static inline uint32_t msf1_u32(const uint8_t* p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

/* Parse one v1 extension. Returns 0 on success; -1 on an invalid frame with *err set
 * to a static reason string. `ext`/`len` are the payload bytes after the 36B prefix. */
static inline int msf1_parse(const uint8_t* ext, size_t len, msf1_ext_t* out, const char** err) {
    size_t ext_len;
    size_t payload_len;
    size_t pos;
    size_t planes_end;
    uint32_t reserved;
    uint32_t flags;
    uint8_t plane_count;
    uint8_t wire_minor;
    uint8_t i;

    if (err != NULL) {
        *err = "invalid frame";
    }
    if (ext == NULL || out == NULL || len < MSF1_EXT_FIXED_LEN) {
        if (err != NULL) {
            *err = "extension shorter than the fixed header";
        }
        return -1;
    }
    if (ext[0] != 'M' || ext[1] != 'S' || ext[2] != 'F' || ext[3] != '1') {
        if (err != NULL) {
            *err = "bad magic";
        }
        return -1;
    }
    ext_len = (size_t)msf1_u32(ext + 4);
    flags = msf1_u32(ext + 8);
    payload_len = (size_t)msf1_u32(ext + 12);
    plane_count = ext[16];
    wire_minor = ext[17];
    reserved = (uint32_t)msf1_u16(ext + 18);

    if (reserved != 0) {
        if (err != NULL) {
            *err = "reserved field not zero";
        }
        return -1;
    }
    if ((flags & MSF1_FLAG_RESERVED_MASK) != 0u) {
        if (err != NULL) {
            *err = "unsupported reserved flag bits";
        }
        return -1;
    }
    if (wire_minor > MSF1_CURRENT_WIRE_MINOR &&
        (flags & MSF1_FLAG_REQUIRED_EXTENSION) != 0u) {
        if (err != NULL) {
            *err = "unsupported required extension minor";
        }
        return -1;
    }
    if (plane_count > MSF1_MAX_PLANES) {
        if (err != NULL) {
            *err = "plane_count above 3";
        }
        return -1;
    }
    if (ext_len < MSF1_EXT_FIXED_LEN || (ext_len % 4u) != 0u || ext_len > len) {
        if (err != NULL) {
            *err = "ext_len out of range";
        }
        return -1;
    }
    if (payload_len != len - ext_len) {
        if (err != NULL) {
            *err = "payload_len does not match the received bytes";
        }
        return -1;
    }
    planes_end = MSF1_EXT_FIXED_LEN + (size_t)plane_count * MSF1_PLANE_DESC_LEN;
    if (planes_end > ext_len) {
        if (err != NULL) {
            *err = "plane descriptors exceed ext_len";
        }
        return -1;
    }

    out->wire_minor = wire_minor;
    out->flags = flags;
    out->payload_len = (uint32_t)payload_len;
    out->plane_count = plane_count;
    out->ext_len = (uint32_t)ext_len;
    out->payload = ext + ext_len;
    out->tlv_pos = (uint32_t)planes_end;

    for (i = 0; i < plane_count; ++i) {
        const uint8_t* p = ext + MSF1_EXT_FIXED_LEN + (size_t)i * MSF1_PLANE_DESC_LEN;
        msf1_plane_t plane;
        size_t start;
        size_t end;
        plane.offset = msf1_u32(p);
        plane.stride = msf1_u32(p + 4);
        plane.width = msf1_u32(p + 8);
        plane.height = msf1_u32(p + 12);
        if (plane.stride < plane.width) {
            if (err != NULL) {
                *err = "plane stride smaller than width";
            }
            return -1;
        }
        start = (size_t)plane.offset;
        if (plane.stride != 0 && (size_t)plane.height > (size_t)-1 / (size_t)plane.stride) {
            if (err != NULL) {
                *err = "plane stride*height overflow";
            }
            return -1;
        }
        end = start + (size_t)plane.stride * (size_t)plane.height;
        if (end < start || end > payload_len) {
            if (err != NULL) {
                *err = "plane exceeds payload";
            }
            return -1;
        }
        out->planes[i] = plane;
    }

    /* Validate the TLV chain once (unknown tags are skipped, malformed padding is fatal). */
    pos = planes_end;
    while (pos < ext_len) {
        size_t tlv_len;
        size_t pad;
        if (pos + MSF1_TLV_HEADER_LEN > ext_len) {
            if (err != NULL) {
                *err = "truncated TLV header";
            }
            return -1;
        }
        tlv_len = (size_t)msf1_u16(ext + pos + 2);
        pos += MSF1_TLV_HEADER_LEN;
        if (pos + tlv_len > ext_len) {
            if (err != NULL) {
                *err = "TLV length exceeds ext_len";
            }
            return -1;
        }
        pos += tlv_len;
        pad = (4u - (tlv_len % 4u)) % 4u;
        if (pos + pad > ext_len) {
            if (err != NULL) {
                *err = "TLV padding exceeds ext_len";
            }
            return -1;
        }
        pos += pad;
    }
    return 0;
}

/* Iterate TLVs. *pos starts at fx->tlv_pos (caller-owned). Returns 1 with *tlv filled,
 * 0 at the end of the chain; the chain was validated by msf1_parse(). */
static inline int msf1_tlv_next(const uint8_t* ext, const msf1_ext_t* fx, uint32_t* pos, msf1_tlv_t* tlv) {
    size_t p;
    size_t len;
    size_t pad;
    if (ext == NULL || fx == NULL || pos == NULL || tlv == NULL) {
        return 0;
    }
    p = (size_t)*pos;
    if (p >= (size_t)fx->ext_len) {
        return 0;
    }
    tlv->tag = msf1_u16(ext + p);
    tlv->len = msf1_u16(ext + p + 2);
    len = (size_t)tlv->len;
    tlv->value = ext + p + MSF1_TLV_HEADER_LEN;
    p += MSF1_TLV_HEADER_LEN + len;
    pad = (4u - (len % 4u)) % 4u;
    p += pad;
    *pos = (uint32_t)p;
    return 1;
}

#endif /* MEDIASERVO_EXAMPLES_FRAME_V1_H */