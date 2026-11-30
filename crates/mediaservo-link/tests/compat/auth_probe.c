/* auth_probe — cross-user attach_auth probe (PLAN ruling 29).
 *
 * Usage: auth_probe <endpoint> <role> <trusted_vk.pem>
 * Exit 0 = attach_auth succeeded; 2 = denied/failed (message on stdout).
 */
#include <stdio.h>

#include <mediaservo/link.h>

int main(int argc, char** argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: %s <endpoint> <role> <trusted_vk.pem>\n", argv[0]);
        return 2;
    }
    mediaservo_link_bus_t* bus = NULL;
    int rc = mediaservo_link_bus_attach_auth(argv[1], argv[2], argv[3], &bus);
    if (rc != MEDIASERVO_OK) {
        char err[512];
        mediaservo_link_last_error(err, sizeof(err));
        printf("[auth-probe] role=%s DENY rc=%d err=%s\n", argv[2], rc, err);
        return 2;
    }
    printf("[auth-probe] role=%s OK\n", argv[2]);
    mediaservo_link_bus_close(bus);
    return 0;
}