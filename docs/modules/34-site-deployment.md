# Site Deployment Manual (Offline Production Image) — Deployment Engineer

> **This manual = the deployment engineer's handbook** (first install and
> go-live: system tuning / firewall / SELinux / offline load → start → verify /
> credential handover / rollback drill). It ships in the delivery folder as
> `DEPLOY-MANUAL.md`.
> **Day-2 operations (start/verify/logs/backup/troubleshooting/upgrade/rollback/
> cheat card) live in the companion `OPS-MANUAL.md`.**
> Scope = the offline delivery folder (one directory); target environment =
> restricted intranet Linux sites (no internet, no image registry) — any
> distro with docker-ce 20.10+, the compose v2 plugin, and systemd; distro
> specifics live in Appendix A.
> Applies to the image tag shipped in this folder (`msrtc-server-<tag>.tar`).

## 0. Delivery Set and Boundaries

The deliverable is one directory `msrtc-server-image-<tag>/` (one folder per
release; copying that folder IS the handover). The folder is assembled under
`out/images/`; the same set is also written as one archive
`out/packages/<brand>-server-image-<tag>-<os>-<arch>.tar.gz` (transport form,
`.env` never included) so `out/packages/` stays archive-only. `MANIFEST` records
the image `os`/`arch`:

| File | Purpose |
|---|---|
| `msrtc-server-<tag>.tar` | `docker save` image archive (dual tags: `<tag>` + `latest`) |
| `SHA256SUMS` | sha256 manifest of the tar (handover reconciliation) |
| `MANIFEST` | artifact identity: tag, tar sha256, image Id, build/packaging revisions — `verify-deploy.sh` needs it, do not drop it |
| `docker-compose.yml` | production compose (single container: service + gateway + process manager) |
| `.env.example` | four-variable contract template (copy to `.env` and fill) |
| `verify-deploy.sh` | post-upgrade self-check: package tag + image Id vs what is actually running |
| `DEPLOY-MANUAL.md` | this manual |
| `OPS-MANUAL.md` | site operations manual (day-2: verify/logs/backup/upgrade/troubleshooting) |

**Single-container topology**: `msrtc-server` (server + caddy + oxmgr as PID1).
oxmgr shepherds the server/web processes; caddy serves browsers on 8080, while
9800 is the direct host-agent face. **No separate proxy container.** Runtime
base: debian:bookworm-slim.

**Rollback boundary = image + configuration level**: rollback = re-load the old
tar + re-pin `TAG` in `.env`; data volumes are untouched. The volume-level
backup and restore procedure is documented in module 35 §7.1.

## 1. Prerequisite: docker-ce (any mainstream Linux)

The stack ships as an offline image + compose; the host only needs:

- **docker-ce 20.10+** with the **compose v2 plugin**
- **systemd** (docker.service enabled at boot)
- root/sudo for the install-time steps

Install per your distribution — see **Appendix A** for the per-distro recipes
(CentOS 8 vault / Rocky / Alma / RHEL / Ubuntu / Debian, incl. offline rpm/deb
fetch). Verify after install:

```bash
systemctl enable --now docker
docker compose version   # must print a v2.x
```

## 2. System Tuning

> Commands in this section write system state — run them **as root**
> (`sudo -s`, the usual site posture) or prefix with `sudo`. For the §2.1
> heredoc use `sudo tee` instead of `>` redirection (plain redirection runs
> as your own user and hits Permission denied on `/etc/sysctl.d/`).

### 2.1 UDP sysctl (SFU RTP receive path)

```bash
cat > /etc/sysctl.d/99-msrtc.conf <<'EOF'
net.core.rmem_max = 16777216
net.core.netdev_max_backlog = 5000
EOF
sysctl --system
```

### 2.2 Firewall Ports (firewalld — RHEL family; ufw equivalents in Appendix A)

| Port | Proto | Purpose |
|---|---|---|
| 8080 | tcp | browser / caddy entry (admin/voice/API/WS reverse proxy) |
| 9800 | tcp | host-agent direct /ws |
| 20000 | udp | SFU RTC |
| 2222 | tcp | ssh maintenance (`${SSH_PORT:-2222}:22`) |

```bash
firewall-cmd --permanent --add-port=8080/tcp
firewall-cmd --permanent --add-port=9800/tcp
firewall-cmd --permanent --add-port=20000/udp
firewall-cmd --permanent --add-port=2222/tcp
firewall-cmd --reload
```

### 2.3 SELinux (RHEL family; Ubuntu/Debian use AppArmor — usually no action)

Named volumes get their labels managed by docker; enforcing mode usually just
works. Bind mounts may need the `:z` suffix. **Do NOT blanket-disable
SELinux**; on denials check `ausearch -m avc -ts recent` first and refine the
policy from the audit log.

## 3. Offline Deployment

```bash
# 1) Reconcile + load the image (no internet needed)
sha256sum -c SHA256SUMS
docker load -i msrtc-server-<tag>.tar      # loads both <tag> and latest

# 2) Fill in .env (four-variable contract)
cp .env.example .env
vi .env
```

`cp .env.example .env` applies to the **deploy folder** on the site. If you are a
maintainer rehearsing a drill, do it in a *copy* of the delivered folder: a `.env`
left in the delivered set is site secrets, and packaging refuses to run over it.

Required `.env` values:

```ini
TAG=<tag>                          # image pin (rollback = re-pin the old tag)
MEDIASERVO_SFU_ANNOUNCED_IP=<IP>   # see §3.1 multi-NIC hard rule
MEDIASERVO_ADMIN_PASSWORD=<pass>    # first-boot admin bootstrap (see §5)
SSH_PORT=2222                      # host-side ssh maintenance port
# Plain-HTTP sites (default compose Caddy on 8080 / host-agent 9800):
# MEDIASERVO_ALLOW_INSECURE_HTTP=1  # explicit opt-in; the server refuses non-loopback plain HTTP otherwise
# TLS sites: terminate at Caddy/your proxy and configure tls: or
# auth.allow_insecure_http in etc/server.yaml instead (leave the flag unset).
```

```bash
# 3) Start the stack (bare docker compose; no CLI/pixi dependency)
docker compose --env-file .env up -d
docker compose --env-file .env ps        # expect healthy

# 4) Prove you are on this package's build (not the previous one)
bash ./verify-deploy.sh                  # PASS prints the tag + image Id; FAIL names the mismatch
```

### 3.1 Multi-NIC Hard Rule

**On site you MUST set `MEDIASERVO_SFU_ANNOUNCED_IP` explicitly to an IP that
is reachable by clients** (public/LAN). Auto-detection joins all NIC IPs with
commas, but the SFU only takes the **first one** — on multi-NIC hosts the
first IP is often an unreachable internal interface → **silent ICE failure**
(signaling works, media does not). Auto-detection is a development convenience
only; do not rely on it on site. The compose `${VAR:?}` empty-value fail-fast
is the bottom line.

## 4. Deployment Verification

```bash
# Which build is actually running (package tag + image Id vs the container)
bash ./verify-deploy.sh
# Health (composite probe on 8080: gateway + routing + service)
curl --noproxy '*' -f http://<IP>:8080/health
# admin / voice content check (via 8080)
curl --noproxy '*' -s http://<IP>:8080/admin  | grep -o '<title>[^<]*</title>'   # MediaServo Admin
curl --noproxy '*' -s http://<IP>:8080/voice/ | grep -o '<title>[^<]*</title>'   # MediaServo Voice
# host-agent direct face
curl --noproxy '*' -f http://<IP>:9800/health
# admin first login
curl --noproxy '*' -s -X POST http://<IP>:8080/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"<pass>"}'    # expect a token back
```

> curl from the host to localhost can be hijacked by `http_proxy` (502) —
  always pass `--noproxy '*'`.

Browser: `http://<IP>:8080/admin` to log in (admin/password), and
`http://<IP>:8080/voice/` for the intercom page. Media publish verification:
see the drill in §7.

## 5. Credential Handover

- **admin password**: `MEDIASERVO_ADMIN_PASSWORD` in `.env` only bootstraps the
  first boot (init writes it into `etc/accounts.yaml`, persisted in the named
  volume). **Rotate after handover via the admin API**
  (`POST /api/admin/accounts*`, hot-effective). After rotation the old value in
  `.env` no longer affects existing accounts (init is the sole first-boot
  writer; later password changes are owned by the account table). The password
  never appears in the container process env (the entrypoint unsets it after
  init).
- **ssh key**: key-only (password login disabled), user `mediaservo` (uid 1000,
  root login disabled). Host keys + `authorized_keys` persist in the etc volume
  (`etc/ssh/`, **never baked into the image**). Deliver the public key:

  ```bash
  # Append the ops public key into the etc volume (container path
  # /opt/msrtc/etc/ssh/authorized_keys)
  docker compose --env-file .env exec -T server sh -c \
    'cat >> /opt/msrtc/etc/ssh/authorized_keys' < ops_id_ed25519.pub
  docker compose --env-file .env exec -T server sh -c \
    'chown mediaservo:mediaservo /opt/msrtc/etc/ssh/authorized_keys; chmod 600 /opt/msrtc/etc/ssh/authorized_keys'
  ssh -p 2222 mediaservo@<IP>    # verify key login
  ```

  Optional hardening — restrict the ssh port to the ops subnet (examples):

  ```bash
  firewall-cmd --permanent --add-rich-rule='rule family=ipv4 source address=<ops-cidr> port port=2222 protocol=tcp accept'
  ufw allow from <ops-cidr> to any port 2222 proto tcp
  ```

  > The account shadow field is `*` (password disabled but account usable) —
    the `!` locked state left by `useradd` makes sshd with `UsePAM no` reject
    pubkey auth; the image fixes the shadow field (`usermod -p '*'`).

### Signaling PSK: pin, migrate, rotate

The signaling PSK authenticates every host/vehicle streaming client. By default
init generates a random one at FIRST boot and persists it in the etc volume;
restarts, upgrades and rollbacks never change it. It changes ONLY when the data
volume is recreated (`docker compose down -v`, a volume/project rename, or a
host migration) — which invalidates every client at once. To make those events
a no-op:

- **Pin it (recommended for fleets)**: set `MEDIASERVO_PSK` in `.env` (generate
  with `openssl rand -hex 32`). A valid value (letters/digits/`-`/`_`, 16–256
  chars) is written into the volume at first boot instead of a random one; an
  invalid value REFUSES TO START — the container lands in Exited with the init
  error in the logs (fix `.env`, then `up -d` again). First-boot-only: an existing
  volume is never rotated by env changes. KEEP the line after handover — it is
  the recovery seed; protect `.env` (`chmod 600`).
- **Migrate / pre-seed (zero-code alternative)**: before the first `up`, place
  a server.yaml containing the target `psk:` into the empty `msrtc_data` volume
  (0600); init's first-writer-wins then keeps it. Pre-seeded values bypass the
  env validation — use the same legal charset (hex) anyway.
- **Rotate (deliberate)**: the admin API PSK rotation writes the new value back
  to disk — then update the fleet clients; or change `.env` + `down -v &&
  up -d` and redeploy the new value.

## 6. Operations

```bash
# Backup (bare docker on site; uses the delivered image's own tar, no internet
# dependency)
docker run --rm --entrypoint sh -v msrtc_data:/data:ro \
  -v "$PWD/backup:/backup" msrtc-server:<tag> \
  -c 'tar czf /backup/msrtc_data.tar.gz -C /data .'
# recordings, logs, diag and diag-capture volumes: same pattern
# (msrtc_recordings / msrtc_logs / msrtc_diag / msrtc_diag-capture; named
# <project>_<role>, project = the compose name, msrtc by default). Five volumes
# total: data (etc), recordings, logs, diag (run/diag), diag-capture (run/diag-capture).
docker run --rm --entrypoint sh -v msrtc_diag:/data:ro \
  -v "$PWD/backup:/backup" msrtc-server:<tag> \
  -c 'tar czf /backup/msrtc_diag.tar.gz -C /data .'
# Logs persist across recreates and are capped at runtime by the in-container
# janitor (server-diag) for BOTH .out.log and .err.log with external renames;
# no manual host cron is needed (removed old out-only advice).

# Logs (oxmgr file face, run/logs/*.out.log and *.err.log; NOT docker logs)
docker compose --env-file .env exec server sh -c 'tail -50 /opt/msrtc/run/logs/*.out.log /opt/msrtc/run/logs/*.err.log'

# Graceful stop (image STOPSIGNAL is SIGINT; oxmgr on SIGINT stops apps
# gracefully, while SIGTERM would hang with apps attached)
docker compose --env-file .env stop      # takes the SIGINT path, ~1s exit 0
```

Resources: only `mem_limit` is set (CPU unlimited for RTP bursts); the default
comes from a standard-tier (10 rooms / 20 peers at 720p) load measurement
(peak × 1.3 rounded up to 512MB) — see the MEM_LIMIT ladder in `.env.example`
before raising it.

## 6.1 Server Diagnostics (Bundles)

- **Config layering**: structure tier is `diag:` in
  `/opt/<brand>/etc/server.yaml` (defaults: enabled=true, out_dir=`run/diag`,
  slice 60s / 256 MiB, quota 4 GiB, floor 2 GiB, retention 72h=259200s,
  lock budget 1 GiB). Runtime tier is the nested `diag.runtime:` subtree in
  `/opt/<brand>/etc/server.yaml` (hot-reloaded by server-diag without restart;
  invalid values keep the previous effective config, invalid startup values
  fall back to defaults with a WARN; the legacy `etc/diag.runtime.yaml` file is
  read only as a compatibility fallback — migrate it with `config migrate`).
  Changing static `diag:` fields requires `restart` (brief stream
  interruption); existing `server.yaml` is never rewritten and a missing
  `diag:` section stays disabled (new install templates default enabled).
- **Volume/backup**: add the `diag` named volume mounted at
  `/opt/<brand>/run/diag` (slices/bundles) and the `diag-capture` named volume
  mounted at `/opt/<brand>/run/diag-capture` (temporary encrypted capture).
  Back up five volumes (data, recordings, logs, diag, diag-capture) and restore
  per volume; either diag volume can be recreated empty without touching
  auth/config, but loses retained slices/bundles (or pending captures).
- **Bundles page**: Admin → Bundles (`/bundles`) lists sealed slices and
  complete bundles (state in the page header). List/status are visible to
  admin + dispatcher; download is admin-only (short-lived signed ticket,
  audited, `no-store`/`no-referrer`; ordinary link, not Blob).
- **Capture window**: operator writes `<out_dir>/capture-window` as the
  `mediaservo` user (e.g. `docker compose exec --user mediaservo server ...`
  with 0600 atomic tmp+rename); JSON `{v:1,duration_secs,note}`; max 300s.
  Same-uid 0600 is an anti-exfiltration boundary, not protection from a
  compromised same-uid process. Captured credential files are encrypted and
  auto-deleted after 24h; rotation = delete `etc/diag-capture.key`, rerun
  `<prefix>/bin/<brand>-server init <prefix>` and restart (old capture files
  become undecryptable; old tickets invalid).
- **Control-file trust boundary**: local FrameBus/control files are same-uid
  trust, not identity authentication; only `mediaservo`-owned regular files
  with 0600 are accepted.

## 7. Rollback Drill (image + configuration level)

```bash
# The previous release's SET stays on site (its own folder, marked SUPERSEDED);
# only the tar moves, and .env stays in the CURRENT deploy folder.
docker load -i ../msrtc-server-image-<old-tag>/msrtc-server-<old-tag>.tar
sed -i 's/^TAG=.*/TAG=<old-tag>/' .env       # re-pin the old tag
docker compose --env-file .env up -d         # recreates onto the old image; volumes untouched
curl --noproxy '*' -f http://<IP>:8080/health
# NOTE: do not run verify-deploy.sh after a rollback — it proves "the package in
# this folder is running" (expected tag comes from .env.example), so a correct
# rollback to an older tag is supposed to FAIL it.
# admin login still works after rollback (accounts.yaml persists in the named
# volume and survives version changes)
```

## 8. Appendix: Full Offline Drill Record (Acceptance)

> Acceptance = one complete offline drill record. The table below is the drill
> run on 2026-11-18 on the dev host (Ubuntu 20.04, simulating a restricted
> site: only the delivery tar, no external image pulls). Ports and IPs in the
> table are drill-environment values (isolated offsets); the site uses the
> standard ports from §2.2.
>
> The file names below are **that run's** tag (`0.1.3`). Run the commands with
> your own package's tag — the one on the folder you were handed.

| # | Action | Result |
|---|---|---|
| 1 | `sha256sum -c SHA256SUMS` | `msrtc-server-0.1.3.tar: OK` |
| 2 | `docker load -i msrtc-server-0.1.3.tar` | loaded dual tags `msrtc-server:0.1.3` + `:latest` |
| 3 | `cp .env.example .env`, fill TAG/ANNOUNCED_IP=127.0.0.1/ADMIN_PASSWORD/SSH_PORT | four variables ready |
| 4 | `docker compose --env-file .env up -d` (offset ports for isolation) | `msrtc-server-1 Up (healthy)` |
| 5 | `curl --noproxy '*' :18080/health` | 200 |
| 6 | /admin vs /voice title check | MediaServo Admin / MediaServo Voice (distinct ✓) |
| 7 | admin first login POST /api/auth/login | JWT token ✓ |
| 8 | ssh key injection + `ssh -p 12222 mediaservo@127.0.0.1` | SSH_OK uid=1000 ✓ |
| 9 | `data backup` (prod image tar) | current release backs up five volumes (data/recordings/logs/diag/diag-capture) incl. server.yaml/accounts/Caddyfile, **no alpine pull** ✓ |
| 10 | down → up (same volumes) | admin login survives, PSK not regenerated ✓ |
| 11 | `docker compose stop` (STOPSIGNAL SIGINT) | exit 0 in ~1s ✓ |
| 12 | Rollback: re-load tar + re-pin TAG + up | healthy, login survives ✓ |

**Conclusion**: the full offline chain (load → up → browser → login → backup →
persistence → graceful stop → rollback) is green; the explicit multi-NIC
ANNOUNCED_IP rule and the admin/ssh credential handover flows are verified.


## Appendix A: Per-Distribution Recipes (docker-ce / firewall / LSM / offline fetch)

| Distro | Install docker-ce | Firewall | LSM | Offline fetch |
|---|---|---|---|---|
| CentOS 8 (EOL) | vault repo fix + docker-ce repo (below) | firewalld (§2.2) | SELinux (§2.3) | `dnf download --resolve ...` -> `dnf localinstall *.rpm` |
| Rocky / Alma 8-9 | docker-ce repo (dnf) | firewalld (§2.2) | SELinux (§2.3) | same as CentOS 8 |
| RHEL 8-9 | docker-ce repo (dnf) | firewalld (§2.2) | SELinux (§2.3) | same |
| Ubuntu 20.04+ | docker-ce repo (apt) | ufw | AppArmor (no action) | `apt-get download ...` -> `apt install ./*.deb` |
| Debian 11+ | docker-ce repo (apt) | ufw / nftables | AppArmor (no action) | same as Ubuntu |

**CentOS 8 vault fix** (EOL — `mirror.centos.org` is dead):

```bash
sed -i 's|mirror.centos.org|vault.centos.org|g; s|^#baseurl|baseurl|g; s|^mirrorlist|#mirrorlist|g' \
    /etc/yum.repos.d/CentOS-*.repo
dnf install -y dnf-utils
dnf config-manager --add-repo https://download.docker.com/linux/centos/docker-ce.repo
dnf install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
```

**RHEL / Rocky / Alma** (live repos):

```bash
dnf config-manager --add-repo https://download.docker.com/linux/centos/docker-ce.repo
dnf install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
```

**Ubuntu / Debian** (replace `<ubuntu|debian>` with your series):

```bash
apt-get update && apt-get install -y ca-certificates curl
install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/<ubuntu|debian>/gpg -o /etc/apt/keyrings/docker.asc
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] \
  https://download.docker.com/linux/<ubuntu|debian> $(. /etc/os-release && echo $VERSION_CODENAME) stable" \
  > /etc/apt/sources.list.d/docker.list
apt-get update && apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
```

**Firewall equivalents** (port set from §2.2): firewalld `firewall-cmd
--permanent --add-port=<port>/<proto>` + `--reload`; ufw `ufw allow
<port>/<proto>`.

If a recipe fails on your distro version, fall back to the official Docker
docs for that distro (fetch them on an internet-connected machine); everything
else in this manual is distro-neutral.

## Appendix B: Legacy UDP Range Revival (only for legacy-image rollback)

The 40000-40100/udp mapping was removed from the delivered compose (unused by
the current single-port SFU model on 20000/udp). Only if you roll back to a
legacy image that needs the range, re-add under `services.server.ports`:

    - "${SFU_PORT_RANGE:-40000-40100}:40000-40100/udp"

and open it in the host firewall (`firewall-cmd --permanent --add-port=40000-40100/udp`
+ `--reload`, or the Appendix A equivalent for your distro).

## On-demand publishing (deployment manual)

- host.yaml `publish_mode: on_demand` (default `always`; legal values
  `always|on_demand`, entry overrides `defaults.streams.publish_mode`). Requires
  signaling dialect v5 on server/host/gateway; mixed old endpoints fall back to
  always.
- After ConfigPush/config change of publish_mode, restart the stream via oxmgr
  Recreate and re-Produce (not an online switch). Rollback to always by editing
  the key and restarting the stream.

## Server Foxglove live bridge (deployment manual)

- `server.yaml` `diag.foxglove_bridge` (default `enabled: false`,
  `bind_host: 127.0.0.1`, `port: 8765`) embeds the shared Foxglove WebSocket
  bridge in `server-diag`. `bind_host` must be a numeric IPv4/IPv6 literal;
  there is no auth/TLS, so non-loopback binds are only for trusted
  networks/firewalls (use loopback + SSH tunnel otherwise).
- Default server profile exposes `/diag/log`, `/diag/system`, `/diag/gpu`,
  `/diag/process`, `/diag/event`, `/diag/rooms`, `/diag/sfu`;
  `/diag/audit`, `/diag/cred`, dynamic `/diag/room/<room_id>` require explicit
  `diag.foxglove_bridge_channels` opt-in (`include_audit`, `include_cred`,
  `include_room_replay`, all default false).
- `server validate` / `server apply` and the server daemon reject malformed
  bridge config; a directly started `server-diag` keeps recording and reports
  `foxglove_bridge=failed: invalid config` (other static errors still refuse
  startup). Disable/rollback by setting `enabled: false` and restarting diag.

### Remote agent diagnostics (MCAP + live bridge)

The `local-mcap` MCP server reads local sealed `.mcap` slices and, via
allowlisted loopback WebSocket endpoints only, live Foxglove bridge data
(`list_live_channels`, `read_live`). Keep the remote bridge bound to loopback
and reach it over SSH local forwarding:

```bash
ssh -N -L 127.0.0.1:18765:127.0.0.1:8765 -p 2222 mediaservo@<server>
# Local MCP environment (restart the MCP server after changing it):
MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS=server=ws://127.0.0.1:18765
```

- Multi-target/cross-host: one local forward port per target, comma-separated
  `name=ws://127.0.0.1:<port>` entries (loopback URLs only; non-loopback
  returns `access_denied`). Optional `ProxyJump` handles bastion hosts. A
  non-loopback bridge bind remains outside this flow (no auth/TLS).
- Live reads are bounded: explicit `topics`, `duration_ms<=10000`, `limit<=5000`,
  `MAX_LIVE_MESSAGE_BYTES=1 MiB`, `MAX_LIVE_TOTAL_BYTES=4 MiB`; messages carry
  `log_time_ns` only (the Foxglove messageData frame has no publish time).
- Historical/forensics slices stay on the sealed `.mcap` path. Copy the needed
  time window with `scp`/`sftp` (the server runtime image has no `rsync`) into a
  private per-target cache root (`0700` dirs, `0600` files), then add it via
  `MEDIASERVO_MCAP_ROOTS` and use `describe_slice` / `read_messages` /
  `verify_slice`. Do not read `.tmp` and clean the cache per retention policy.
- `host.yaml`/`server.yaml` template comments keep the same default-off
  loopback bridge; the same SSH-tunnel env mapping works for host targets.

## Wire evolution rollout note (0.2.0-rc.1)

- Upgrade host + SDK + tools + diag together; `video/raw/<id>` is MSF1 v1 only and the old
  `video/raw/v1/<id>` alias/dual publish is gone. Same-name topic old/new processes cannot coexist
  (service attributes reject with `VersionMismatch`).
- Deployment order: inventory external v0 consumers → stop instance → `host token renew <dir>`
  (backup + `[0,1]` capability) → `host doctor <dir>` → start new instance. JSON/telemetry/control/diag
  topics remain `wire.major=0`; old v0-only tokens are only rejected on pixel paths.
- Rollback uses the complete old directory/token backup; never mix old/new binaries or run a new
  binary against old v0 topics. Evidence gates: `scripts/e2e-framebus-wire-v1.sh --isolated
  [--negative]`, `check-topic-catalog.sh`, `token_migration`.
