/* consumer_v0 — compatibility fixture: the v0 consumption surface only
 * (attach_file -> subscribe -> recv loop). It never registers a callback and never touches
 * the v1-only APIs; a v2 frame is counted and reported, never parsed.
 *
 * Usage: consumer_v0 <token_path> <topic> <seconds>
 * Output: [compat-v0] topic=... frames=N wire_max=K bad_v1=B last_bytes=L
 */
#define _POSIX_C_SOURCE 200809L

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#include <mediaservo/link.h>

#include "frame_v1.h"

static uint64_t now_mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

int main(int argc, char** argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: %s <token_path> <topic> <seconds>\n", argv[0]);
        return 2;
    }
    const char* token = argv[1];
    const char* topic = argv[2];
    const int seconds = atoi(argv[3]);

    mediaservo_link_bus_t* bus = NULL;
    int rc = mediaservo_link_bus_attach_file(token, &bus);
    if (rc != MEDIASERVO_OK) {
        char err[512];
        mediaservo_link_last_error(err, sizeof(err));
        fprintf(stderr, "attach failed: %s\n", err);
        return 1;
    }
    mediaservo_link_stream_t* stream = NULL;
    rc = mediaservo_link_bus_subscribe(bus, topic, &stream);
    if (rc != MEDIASERVO_OK) {
        char err[512];
        mediaservo_link_last_error(err, sizeof(err));
        fprintf(stderr, "subscribe failed: %s\n", err);
        mediaservo_link_bus_close(bus);
        return 1;
    }

    static uint8_t buf[4 * 1024 * 1024];
    const uint64_t deadline = now_mono_ns() + (uint64_t)seconds * 1000000000ull;
    uint64_t frames = 0;
    uint64_t bad_v1 = 0;
    uint64_t last_bytes = 0;
    unsigned wire_max = 0;

    while (now_mono_ns() < deadline) {
        mediaservo_frame_meta_t meta;
        size_t len = 0;
        rc = mediaservo_link_bus_recv(stream, &meta, buf, sizeof(buf), &len);
        if (rc == MEDIASERVO_LINK_ERR_CLOSED) {
            break;
        }
        if (rc != MEDIASERVO_OK) {
            continue; /* timeout/empty poll: keep waiting */
        }
        ++frames;
        last_bytes = (uint64_t)len;
        if (meta.version > wire_max) {
            wire_max = meta.version;
        }
        if (meta.version == 1) {
            msf1_ext_t ext;
            const char* err = NULL;
            if (msf1_parse(buf, len, &ext, &err) != 0) {
                ++bad_v1;
            }
        }
        /* version >= 2: delivered but opaque — deliberately not parsed */
    }

    printf("[compat-v0] topic=%s frames=%llu wire_max=%u bad_v1=%llu last_bytes=%llu\n", topic,
           (unsigned long long)frames, wire_max, (unsigned long long)bad_v1,
           (unsigned long long)last_bytes);
    fflush(stdout);
    mediaservo_link_bus_close(bus);
    mediaservo_link_stream_close(stream);
    return 0;
}