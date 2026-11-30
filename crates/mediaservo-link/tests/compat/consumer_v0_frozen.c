/* consumer_v0_frozen — frozen v0 consumer fixture (PLAN §1.10 / ruling 30).
 *
 * Deliberately uses ONLY the pre-B0a C ABI surface:
 *   mediaservo_link_bus_attach(endpoint, token_pem, vk_pem)
 *   mediaservo_link_bus_subscribe / mediaservo_link_bus_recv / close
 * No attach_file, no on_frame, no list_topics, no v1 parser: this file is the "old SDK"
 * call shape. It is frozen (copy, not a wrapper) so later API additions cannot leak in.
 *
 * Usage: consumer_v0_frozen <token.jwt> <vk.pem> <topic> <seconds>
 * Output: [compat-v0-frozen] topic=... frames=N wire_max=K
 */
#define _POSIX_C_SOURCE 200809L

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <mediaservo/link.h>

static uint64_t now_mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static char* read_text(const char* path) {
    FILE* f = fopen(path, "rb");
    if (f == NULL) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    long n = ftell(f);
    if (n < 0) { fclose(f); return NULL; }
    rewind(f);
    char* buf = (char*)malloc((size_t)n + 1);
    if (buf == NULL) { fclose(f); return NULL; }
    size_t got = fread(buf, 1, (size_t)n, f);
    fclose(f);
    buf[got] = '\0';
    return buf;
}

int main(int argc, char** argv) {
    if (argc < 5) {
        fprintf(stderr, "usage: %s <token.jwt> <vk.pem> <topic> <seconds>\n", argv[0]);
        return 2;
    }
    char* token = read_text(argv[1]);
    char* vk = read_text(argv[2]);
    if (token == NULL || vk == NULL) {
        fprintf(stderr, "read token/vk failed\n");
        free(token);
        free(vk);
        return 1;
    }
    const char* topic = argv[3];
    const int seconds = atoi(argv[4]);

    mediaservo_link_bus_t* bus = NULL;
    /* Old ABI: PEM strings, endpoint reserved. */
    int rc = mediaservo_link_bus_attach("", token, vk, &bus);
    free(token);
    free(vk);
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
    unsigned wire_max = 0;
    while (now_mono_ns() < deadline) {
        mediaservo_frame_meta_t meta;
        size_t len = 0;
        rc = mediaservo_link_bus_recv(stream, &meta, buf, sizeof(buf), &len);
        if (rc == MEDIASERVO_LINK_ERR_CLOSED) break;
        if (rc != MEDIASERVO_OK) continue;
        ++frames;
        if (meta.version > wire_max) wire_max = meta.version;
    }

    printf("[compat-v0-frozen] topic=%s frames=%llu wire_max=%u\n", topic,
           (unsigned long long)frames, wire_max);
    fflush(stdout);
    mediaservo_link_bus_close(bus);
    mediaservo_link_stream_close(stream);
    return 0;
}