/*
 * framebus_stats.c — minimal FrameBus consumer (pure C11, C ABI only).
 *
 * Subscribes to every shared video topic (or the ones given with --topic) and prints one stats line
 * per topic every --interval-ms from inside the frame callback:
 *
 *   [stats] topic=video/raw/cam0 wire=1 fmt=I420 1920x1080 fps=30.0 latency_avg_ms=12.34 frames=90 gaps=0 bad=0 planes=3
 *
 * Build (inside the SDK tree, lib in ../lib):
 *   cc -std=c11 -O2 -I include -I examples/sdk/common examples/sdk/c/framebus_stats.c \
 *      -L lib -lmediaservo_link -o framebus_stats
 *
 * Usage:
 *   ./framebus_stats --token /path/etc/link/ros-vision.token --duration 5
 *   ./framebus_stats --caps  /path/etc/link/caps.json --topic video/raw/cam0 --duration 5
 */
#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <mediaservo/link.h>

#include "frame_v1.h"
#include "link_discovery.h"

#define MAX_TOPICS 64
#define TOPIC_LEN 512

typedef struct {
    char topic[TOPIC_LEN];
    uint64_t frames;
    uint64_t gaps;
    uint64_t bad;
    uint64_t seq_last;
    uint64_t last_bytes;
    uint64_t win_frames;
    uint64_t win_start_ns;
    double win_lat_sum_ms;
    uint64_t win_lat_n;
    uint64_t interval_ns;
    unsigned planes;
    uint8_t wire;
    uint8_t fmt;
    uint32_t width;
    uint32_t height;
} stats_t;

static pthread_mutex_t g_print_lock = PTHREAD_MUTEX_INITIALIZER;

static uint64_t now_mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static uint64_t now_epoch_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static const char* fmt_name(uint8_t fmt) {
    switch (fmt) {
        case 1: return "I420";
        case 2: return "NV12";
        case 3: return "RGBA";
        case 4: return "JSON";
        default: return "unknown";
    }
}

/* Print one stats line. Called from the frame callback (per-topic pump thread) and once at exit. */
static void print_stats(stats_t* s, int force) {
    uint64_t now;
    uint64_t elapsed;
    double fps;
    double lat_avg;

    pthread_mutex_lock(&g_print_lock);
    now = now_mono_ns();
    elapsed = now > s->win_start_ns ? now - s->win_start_ns : 0;
    if (!force && elapsed < s->interval_ns) {
        pthread_mutex_unlock(&g_print_lock);
        return;
    }
    if (elapsed == 0) {
        elapsed = 1;
    }
    fps = (double)s->win_frames * 1e9 / (double)elapsed;
    lat_avg = s->win_lat_n > 0 ? s->win_lat_sum_ms / (double)s->win_lat_n : 0.0;
    printf("[stats] topic=%s wire=%u fmt=%s %ux%u fps=%.1f latency_avg_ms=%.2f frames=%llu gaps=%llu bad=%llu planes=%u bytes=%llu\n",
           s->topic,
           (unsigned)s->wire,
           fmt_name(s->fmt),
           (unsigned)s->width,
           (unsigned)s->height,
           fps,
           lat_avg,
           (unsigned long long)s->frames,
           (unsigned long long)s->gaps,
           (unsigned long long)s->bad,
           s->planes,
           (unsigned long long)s->last_bytes);
    fflush(stdout);
    s->win_frames = 0;
    s->win_lat_sum_ms = 0.0;
    s->win_lat_n = 0;
    s->win_start_ns = now;
    pthread_mutex_unlock(&g_print_lock);
}

static void on_frame(mediaservo_link_stream_t* st, const mediaservo_frame_meta_t* meta,
                     const uint8_t* data, size_t len, void* user) {
    stats_t* s = (stats_t*)user;
    uint64_t lat_ns = 0;
    int has_lat = 0;
    (void)st;

    if (meta->version == 1) {
        msf1_ext_t ext;
        const char* err = NULL;
        if (msf1_parse(data, len, &ext, &err) != 0) {
            /* Ruling 8: reject the whole frame, keep the stream, count the drop. */
            s->bad++;
            print_stats(s, 0);
            return;
        }
        s->planes = (unsigned)ext.plane_count;
    } else {
        s->planes = 0;
    }

    if (s->seq_last != 0 && meta->seq != s->seq_last + 1) {
        s->gaps++;
    }
    s->seq_last = meta->seq;
    if (meta->ts_epoch_ns != 0) {
        uint64_t now = now_epoch_ns();
        if (now >= meta->ts_epoch_ns) {
            lat_ns = now - meta->ts_epoch_ns;
            has_lat = 1;
        }
    } else if (meta->ts_mono_ns != 0) {
        uint64_t now = now_mono_ns();
        if (now >= meta->ts_mono_ns) {
            lat_ns = now - meta->ts_mono_ns;
            has_lat = 1;
        }
    }

    s->frames++;
    s->win_frames++;
    s->last_bytes = (uint64_t)len;
    s->wire = meta->version;
    s->fmt = meta->format;
    s->width = meta->width;
    s->height = meta->height;
    if (has_lat) {
        s->win_lat_sum_ms += (double)lat_ns / 1e6;
        s->win_lat_n++;
    }
    print_stats(s, 0);
}

typedef struct {
    char topics[MAX_TOPICS][TOPIC_LEN];
    size_t count;
} topic_list_t;

static void on_topic_info(const mediaservo_topic_info_t* info, void* user) {
    topic_list_t* list = (topic_list_t*)user;
    if (list->count >= MAX_TOPICS || info == NULL || info->topic == NULL ||
        info->topic[0] == '\0') {
        return;
    }
    /* canonical source plane only (video/raw/<id>, no legacy v1 alias) */
    if (strncmp(info->topic, "video/raw/", 10) != 0 ||
        strncmp(info->topic, "video/raw/v1/", 13) == 0) {
        return;
    }
    snprintf(list->topics[list->count], TOPIC_LEN, "%s", info->topic);
    list->count++;
    printf("[topic] %s wire=%u.%u schema=%s\n", info->topic,
           (unsigned)info->wire_major, (unsigned)info->wire_minor,
           info->schema != NULL ? info->schema : "");
}

static void usage(const char* argv0) {
    fprintf(stderr,
            "usage: %s (--token PATH | --caps PATH) [--topic TOPIC]... [--duration SEC] [--interval-ms MS]\n",
            argv0);
}

int main(int argc, char** argv) {
    const char* token = NULL;
    const char* caps = NULL;
    const char* cli_topics[MAX_TOPICS];
    size_t cli_topic_count = 0;
    int duration_s = 5;
    int interval_ms = 1000;
    mediaservo_link_bus_t* bus = NULL;
    mediaservo_link_stream_t* streams[MAX_TOPICS];
    stats_t* stats[MAX_TOPICS];
    topic_list_t listed;
    size_t topic_count = 0;
    size_t i;
    int rc;

    memset(streams, 0, sizeof(streams));
    memset(stats, 0, sizeof(stats));
    memset(&listed, 0, sizeof(listed));

    for (i = 1; i < (size_t)argc; ++i) {
        if (strcmp(argv[i], "--token") == 0 && i + 1 < (size_t)argc) {
            token = argv[++i];
        } else if (strcmp(argv[i], "--caps") == 0 && i + 1 < (size_t)argc) {
            caps = argv[++i];
        } else if (strcmp(argv[i], "--topic") == 0 && i + 1 < (size_t)argc) {
            if (cli_topic_count < MAX_TOPICS) {
                cli_topics[cli_topic_count++] = argv[++i];
            }
        } else if (strcmp(argv[i], "--duration") == 0 && i + 1 < (size_t)argc) {
            duration_s = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--interval-ms") == 0 && i + 1 < (size_t)argc) {
            interval_ms = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--help") == 0 || strcmp(argv[i], "-h") == 0) {
            usage(argv[0]);
            return 0;
        } else {
            usage(argv[0]);
            return 2;
        }
    }
    if (token == NULL && caps == NULL) {
        fd_bus_credential_t found;
        fd_tried_list_t tried;
        tried.count = 0;
        fd_discover_bus_credential(argv[0], &tried, &found);
        if (found.token[0] != '\0') {
            token = found.token;
        } else if (found.caps[0] != '\0') {
            caps = found.caps;
        } else if (cli_topic_count > 0) {
            /* D1=D: zero-config read-only fallback, loud, never silent. */
            fprintf(stderr,
                    "no token/caps found -> open read-only attach (topics: %s)\n"
                    "  read-only; depends on same-host iceoryx2 SHM access; no peer UID check\n",
                    cli_topics[0]);
        } else {
            int t;
            usage(argv[0]);
            fprintf(stderr, "no token/caps found; searched:\n");
            for (t = 0; t < tried.count; ++t) fprintf(stderr, "  %s\n", tried.path[t]);
            return 2;
        }
    }
    if (interval_ms <= 0) {
        interval_ms = 1000;
    }
    if (duration_s < 0) {
        duration_s = 0;
    }

    if (caps != NULL) {
        rc = mediaservo_link_bus_attach_local(caps, &bus);
        fprintf(stderr, "attach_local(%s) rc=%d\n", caps, rc);
    } else if (token != NULL) {
        rc = mediaservo_link_bus_attach_file(token, &bus);
        fprintf(stderr, "attach_file(%s) rc=%d\n", token, rc);
    } else {
        rc = mediaservo_link_bus_attach_open(cli_topics, cli_topic_count, &bus);
        fprintf(stderr, "attach_open(%zu topics) rc=%d\n", cli_topic_count, rc);
    }
    if (rc != MEDIASERVO_OK) {
        char err[512];
        mediaservo_link_last_error(err, sizeof(err));
        fprintf(stderr, "attach failed: %s\n", err);
        return 1;
    }
    {
        uint8_t wire = 0;
        if (mediaservo_link_bus_wire_major(bus, &wire) == MEDIASERVO_OK) {
            printf("[bus] wire=%u\n", (unsigned)wire);
            fflush(stdout);
        }
    }

    if (cli_topic_count > 0) {
        for (i = 0; i < cli_topic_count; ++i) {
            snprintf(listed.topics[listed.count], TOPIC_LEN, "%s", cli_topics[i]);
            listed.count++;
        }
    } else {
        rc = mediaservo_link_list_topics_info(&on_topic_info, &listed);
        if (rc != MEDIASERVO_OK) {
            char err[512];
            mediaservo_link_last_error(err, sizeof(err));
            fprintf(stderr, "list_topics failed: %s\n", err);
            mediaservo_link_bus_close(bus);
            return 1;
        }
    }
    if (listed.count == 0) {
        fprintf(stderr, "no topics to subscribe (is a publisher running?)\n");
        mediaservo_link_bus_close(bus);
        return 2;
    }

    for (i = 0; i < listed.count && topic_count < MAX_TOPICS; ++i) {
        stats_t* s = (stats_t*)calloc(1, sizeof(stats_t));
        if (s == NULL) {
            fprintf(stderr, "out of memory\n");
            break;
        }
        snprintf(s->topic, sizeof(s->topic), "%s", listed.topics[i]);
        s->interval_ns = (uint64_t)interval_ms * 1000000ull;
        s->win_start_ns = now_mono_ns();
        rc = mediaservo_link_bus_subscribe(bus, s->topic, &streams[topic_count]);
        if (rc != MEDIASERVO_OK) {
            char err[512];
            mediaservo_link_last_error(err, sizeof(err));
            fprintf(stderr, "subscribe(%s) failed: %s\n", s->topic, err);
            free(s);
            continue;
        }
        rc = mediaservo_link_stream_on_frame(streams[topic_count], &on_frame, s);
        if (rc != MEDIASERVO_OK) {
            char err[512];
            mediaservo_link_last_error(err, sizeof(err));
            fprintf(stderr, "on_frame(%s) failed: %s\n", s->topic, err);
            mediaservo_link_stream_close(streams[topic_count]);
            streams[topic_count] = NULL;
            free(s);
            continue;
        }
        stats[topic_count] = s;
        topic_count++;
        fprintf(stderr, "subscribed %s\n", s->topic);
    }

    for (int elapsed_ms = 0; elapsed_ms < duration_s * 1000; elapsed_ms += 50) {
        struct timespec ts = {0, 50 * 1000 * 1000};
        nanosleep(&ts, NULL);
    }

    /* bus_close stops/joins every pump (ruling 9), then the stream handles are free to release. */
    mediaservo_link_bus_close(bus);
    bus = NULL;
    for (i = 0; i < topic_count; ++i) {
        mediaservo_link_stream_close(streams[i]);
        streams[i] = NULL;
        print_stats(stats[i], 1);
        free(stats[i]);
    }
    return 0;
}