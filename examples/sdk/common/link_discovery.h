/* link_discovery.h — bus credential discovery for the C tools (link-open-subscribe B4a).
 *
 * C mirror of `link_discovery.hpp` (the three C++ debug tools use that one): the same cascade,
 * MEDIASERVO_LINK_TOKEN/CAPS env -> MEDIASERVO_INSTANCE_DIR -> cwd -> the executable's directory,
 * each tried with the relative instance roots a deployed host tree uses. C11, POSIX stat only.
 *
 * Header-only (static inline) so the C tools agree on "which token did we pick" — a divergent
 * copy is how a debug tool silently reads another instance's bus.
 */
#ifndef FRAMEBUS_TOOLS_LINK_DISCOVERY_H
#define FRAMEBUS_TOOLS_LINK_DISCOVERY_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#define FD_CRED_PATH_MAX 1024
#define FD_CRED_TRIED_MAX 64

/* The candidate buffers are bounded on purpose (paths are short); the compiler cannot prove the
 * four-part snprintf stays under the cap. Scope the suppression to THIS header only. */
#if defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wformat-truncation"
#endif

typedef struct {
    char token[FD_CRED_PATH_MAX];
    char caps[FD_CRED_PATH_MAX];
} fd_bus_credential_t;

typedef struct {
    char path[FD_CRED_TRIED_MAX][FD_CRED_PATH_MAX];
    int count;
} fd_tried_list_t;

static inline int fd_credential_readable(const char *path) {
    struct stat st;
    return path != NULL && stat(path, &st) == 0 && S_ISREG(st.st_mode) ? 1 : 0;
}

static inline void fd_executable_dir(const char *argv0, char *out, size_t cap) {
    const char *slash = strrchr(argv0 != NULL ? argv0 : "", '/');
    if (slash == NULL) {
        snprintf(out, cap, ".");
    } else if (slash == argv0) {
        snprintf(out, cap, "/");
    } else {
        size_t n = (size_t)(slash - argv0);
        if (n >= cap) n = cap - 1;
        memcpy(out, argv0, n);
        out[n] = '\0';
    }
}

static inline void fd_tried_push(fd_tried_list_t *tried, const char *what) {
    if (tried == NULL || tried->count >= FD_CRED_TRIED_MAX) return;
    snprintf(tried->path[tried->count], FD_CRED_PATH_MAX, "%s", what);
    tried->count++;
}

/* First readable candidate into `out` (empty on failure); every attempt appended to `tried`. */
static inline void fd_discover_credential(const char *env_key, const char *instance_rel,
                                          const char *name, const char *argv0,
                                          fd_tried_list_t *tried, char *out, size_t cap) {
    static const char *const rels_tail[] = {
        "", "../", "../../", "../../host/", "out/host/",
    };
    char roots[4][FD_CRED_PATH_MAX];
    int root_count = 0;
    const char *env_value = getenv(env_key);
    char exe_dir[FD_CRED_PATH_MAX];
    size_t i, j;

    out[0] = '\0';
    if (env_value != NULL && *env_value != '\0') {
        if (fd_credential_readable(env_value)) {
            snprintf(out, cap, "%s", env_value);
            return;
        }
        {
            char note[FD_CRED_PATH_MAX];
            snprintf(note, sizeof(note), "%s=%s", env_key, env_value);
            fd_tried_push(tried, note);
        }
    }
    {
        const char *inst = getenv("MEDIASERVO_INSTANCE_DIR");
        if (inst != NULL && *inst != '\0' && root_count < 4)
            snprintf(roots[root_count++], FD_CRED_PATH_MAX, "%s", inst);
    }
    if (root_count < 4) snprintf(roots[root_count++], FD_CRED_PATH_MAX, ".");
    fd_executable_dir(argv0, exe_dir, sizeof(exe_dir));
    if (strcmp(exe_dir, ".") != 0 && root_count < 4)
        snprintf(roots[root_count++], FD_CRED_PATH_MAX, "%s", exe_dir);

    for (i = 0; i < (size_t)root_count; ++i) {
        for (j = 0; j < sizeof(rels_tail) / sizeof(rels_tail[0]); ++j) {
            char candidate[FD_CRED_PATH_MAX];
            snprintf(candidate, sizeof(candidate), "%s/%s%s/%s", roots[i], rels_tail[j],
                     instance_rel, name);
            if (fd_credential_readable(candidate)) {
                snprintf(out, cap, "%s", candidate);
                return;
            }
            fd_tried_push(tried, candidate);
        }
    }
}

/* Read-capable presets first (agent, ros-vision, recorder tokens), then caps.json. */
static inline void fd_discover_bus_credential(const char *argv0, fd_tried_list_t *tried,
                                              fd_bus_credential_t *cred) {
    static const char *const names[] = {"agent.token", "ros-vision.token", "recorder.token"};
    size_t k;
    cred->token[0] = '\0';
    cred->caps[0] = '\0';
    for (k = 0; k < sizeof(names) / sizeof(names[0]); ++k) {
        fd_discover_credential("MEDIASERVO_LINK_TOKEN", "etc/link", names[k], argv0, tried,
                               cred->token, sizeof(cred->token));
        if (cred->token[0] != '\0') return;
    }
    fd_discover_credential("MEDIASERVO_LINK_CAPS", "etc/link", "caps.json", argv0, tried,
                           cred->caps, sizeof(cred->caps));
}

#if defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

#endif /* FRAMEBUS_TOOLS_LINK_DISCOVERY_H */