# MediaServo Container Image Operations Manual

> Ships with the delivery folder. Audience: **site operations staff** — how to
> load, configure, start, verify, operate day-to-day, troubleshoot, and
> upgrade/rollback after receiving the package.
> **First-time install (docker install / kernel tuning / LSM / the
> offline drill) is in the companion `DEPLOY-MANUAL.md`**; this manual only
> carries the self-contained day-2 steps.
> Applies to the image tag shipped in this folder (`msrtc-server-<tag>.tar`).

## 0. What Is in the Package

The deliverable is **one directory** (named `msrtc-server-image-<tag>/`,
assembled under `out/images/`, containing these 8 items). The same set is also
written as `out/packages/<brand>-server-image-<tag>-<os>-<arch>.tar.gz`
(transport form, `.env` excluded):

| File | Description |
|---|---|
| `msrtc-server-<tag>.tar` | image archive (`docker save`; dual tags `<tag>` + `latest`) |
| `SHA256SUMS` | sha256 manifest of the tar (handover reconciliation) |
| `MANIFEST` | artifact identity (tag, tar sha256, image Id) — **required by `verify-deploy.sh`** |
| `docker-compose.yml` | production compose (single container: server + caddy + oxmgr) |
| `.env.example` | configuration template (copy to `.env` and fill) |
| `verify-deploy.sh` | post-upgrade self-check (package tag + image Id vs the running container) |
| `DEPLOY-MANUAL.md` | **deployment engineer manual** (install/tuning/firewall/offline drill/credentials) |
| `OPS-MANUAL.md` | this manual (**day-2 operations**) |

**Single-container topology**: one container runs the whole tree —
`msrtc-server` (signaling + admin + SFU) + `caddy` (8080 web/reverse proxy) +
`oxmgr` (process manager, container PID1). No separate proxy container.

## 1. Preflight

```bash
docker --version                      # needs docker-ce 20.10+
docker compose version                # needs the compose v2 plugin
```

- **Ports**: 8080/tcp (web), 9800/tcp (host direct), 20000/udp (media),
  2222/tcp (ssh maintenance, changeable). First-time install: see DEPLOY-MANUAL.
- **Resources**: `mem_limit` defaults to 512m (measured at the standard tier,
  see §4); reserve disk according to recording volume.
- **Time sync**: keep `chrony` / `systemd-timesyncd` healthy — JWT and TURN
  credentials are time-bound; clock skew breaks logins and media relay.
- **Disk**: run `df -h` before install; plan >= 20 GiB for the data volume
  plus recordings growth (recordings dominate — estimate from camera count).

## 2. Quick Start (5 Steps)

```bash
# 1) Verify the image archive integrity
sha256sum -c SHA256SUMS

# 2) Load the image (no internet needed)
docker load -i msrtc-server-<tag>.tar

# 3) Prepare the configuration
cp .env.example .env
vi .env            # fill the required values from §3

# 4) Start the stack
docker compose --env-file .env up -d

# 5) Check status (wait for healthy; start-period is 60s)
docker compose --env-file .env ps
```

## 3. Configuration (.env)

**Required**

| Variable | Meaning | Note |
|---|---|---|
| `TAG` | image tag (for rollback) | must match the loaded tar's tag |
| `MEDIASERVO_SFU_ANNOUNCED_IP` | SFU announced IP | **on multi-NIC hosts you MUST set the client-reachable IP explicitly** (auto-detection takes the first IP and silently breaks media) |
| `MEDIASERVO_ADMIN_PASSWORD` | first-boot admin password | written to the account table on first boot; change it via the admin UI afterwards |
| `SSH_PORT` | host ssh port (default 2222) | change when it collides with an existing host sshd |
| `MEDIASERVO_ALLOW_INSECURE_HTTP` | explicit plain-HTTP opt-in (`1`) | required for the default plain-HTTP compose entry (`:8080` / `:9800`); leave unset and configure TLS/`auth.allow_insecure_http` for TLS sites — the server refuses non-loopback plain HTTP otherwise |

**Optional**

| Variable | Default | Meaning |
|---|---|---|
| `MEDIASERVO_BRAND` | `msrtc` | tree prefix `/opt/<brand>` + volume paths; changing it requires a matching image |
| `MEDIASERVO_PSK` | _(unset)_ | signaling PSK seed — FIRST-boot-only; a valid value ([A-Za-z0-9_-]{16,256}) is written into the etc volume instead of a random one; an INVALID value refuses to start (container Exited, init error in logs). Keep after handover (recovery seed); details: DEPLOY-MANUAL §5 |
| `MEM_LIMIT` | `512m` | container memory limit (memory only; CPU unlimited); raise per §4 for larger loads |
| `RUST_LOG` | `info` | log level |
| `WEB_PORT`/`AGENT_PORT`/`SFU_PORT` | 8080/9800/20000 | shift the **host-side** ports only; container targets are fixed |

> Do not change the in-container ports (`MEDIASERVO_WEB_PORT` /
> `MEDIASERVO_SFU_PORT`) unless you also change the compose targets and keep
> them 1:1 (see the SFU pitfall in §4.1).

## 4. Port Map and Volumes

| Container | Host default | Proto | Purpose |
|---|---|---|---|
| 8080 | 8080 | tcp | web entry: `/admin` `/voice/` `/api` `/ws` `/health` |
| 9800 | 9800 | tcp | host-agent direct `/ws` |
| 22 | 2222 (`SSH_PORT`) | tcp | ssh maintenance (key-only) |
| 20000 | 20000 (`SFU_PORT`) | udp | SFU media (single-port mux) |

**Volumes** (persistence — required):

| Container path | Contents |
|---|---|
| `/opt/msrtc/etc` | secrets (PSK/JWT), account/device tables, ssh host keys, Caddyfile (generated on first boot) |
| `/opt/msrtc/recordings` | recordings |
| `/opt/msrtc/run/logs` | service logs (oxmgr app `*.out.log` and `*.err.log`) — persist across recreates (upgrades/rollbacks) |
| `/opt/msrtc/run/diag` | diagnostics (`run/diag` slices/bundles) — persist across recreates |
| `/opt/msrtc/run/diag-capture` | 24h encrypted capture (`run/diag-capture`) — persist across recreates |

No volumes = data lost and secrets regenerated on every recreate.

> `run/oxfile.toml` is intentionally NOT persisted: init re-renders it from the
> current `.env` on every first boot, so env changes (e.g. ANNOUNCED_IP) always
> take effect. Persistent text logs are capped at runtime by the in-container
> janitor (server-diag; external rename on BOTH `*.out.log` and `*.err.log`
> for server/web/weaknet/server-diag). No host cron is needed; the janitor
> enforces the runtime cap and reports degradation if oxmgr stops reopening.
> Docker's json-file logging is capped separately (10m × 3).

### 4.1 The SFU Port Pitfall (Important)

Clients connect to the **announced IP : the in-container SFU port (20000)**,
not the host-shifted port. The default `20000:20000` is 1:1 and correct. If you
move the host side to 21000 you must ALSO set `-e MEDIASERVO_SFU_PORT=21000`
**and** `-p 21000:21000/udp` (1:1); otherwise the announced 20000 mismatches
the host 21000 → media breaks (signaling fine, black screen).

> Capacity ladder (`MEM_LIMIT`): **512m** = standard tier (10 rooms / 20 peers
> @720p, MEASURED peak 56.81 MiB, ~9× headroom); **1g** ≈ 2× standard (e.g. 20
> rooms / 40 peers — extrapolated, verify on site); **2g** ≈ 4× standard (e.g.
> 50 rooms / 100 peers — extrapolated, re-measure before relying on it). Memory
> scales with the room/peer object graph, not bitrate; re-measure when doubling
> tiers.

## 5. Verification

```bash
IP=127.0.0.1; P=8080   # replace with the site IP/port

# Which build is actually running (package tag + image Id vs the container)
bash ./verify-deploy.sh

# Health (composite probe: gateway + routing + service)
curl --noproxy '*' -f http://$IP:$P/health

# Web content check (via 8080)
curl --noproxy '*' -s http://$IP:$P/admin  | grep -o '<title>[^<]*</title>'   # MediaServo Admin
curl --noproxy '*' -s http://$IP:$P/voice/ | grep -o '<title>[^<]*</title>'   # MediaServo Voice

# Host direct face
curl --noproxy '*' -f http://$IP:9800/health

# admin first login
curl --noproxy '*' -s -X POST http://$IP:$P/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"<pass>"}'    # expect a token back
```

Browser: log in at `http://<IP>:8080/admin`; the intercom page is
`http://<IP>:8080/voice/`.

> curl from a host that exports `http_proxy` gets hijacked to a 502 when
  targeting localhost — always pass `--noproxy '*'`.

## 6. Day-2 Operations

```bash
# Status
docker compose --env-file .env ps
docker inspect <container> --format '{{.State.Health.Status}}'

# Logs (oxmgr file face run/logs/*.{out,err}.log, NOT docker logs; volume-backed so
# they survive recreates — post-mortem evidence stays after upgrades/rollbacks)
docker compose --env-file .env exec server sh -c 'tail -100 /opt/msrtc/run/logs/*.out.log'

# Log rotation: handled in-container by server-diag janitor (out+err external
# rename, runtime config janitor_max_bytes/max_generations/period). No host cron
# manual log clearing is handled by the janitor.

# Backup (pack the five volumes; uses the image's own tar, no internet needed)
for v in data recordings logs diag diag-capture; do
  docker run --rm --entrypoint sh \
    -v <project>_${v}:/data:ro \
    -v "$PWD/backup:/backup" msrtc-server:<tag> \
    -c "tar czf /backup/msrtc_${v}.tar.gz -C /data ."
done
# (<project> = the compose project name; default msrtc -> msrtc_data ... msrtc_diag-capture)
# Disk sizing: diag quota default 4 GiB + 2 GiB floor + 1 GiB lock budget;
# run/diag-capture has hard caps (64 MiB/file, 256 MiB/dir) and 24h TTL.
# Server diagnostics config: etc/server.yaml `diag:` (structure, restart;
# absent = disabled on old volumes, new installs default enabled) and nested
# `diag.runtime:` (hot-reloaded; legacy etc/diag.runtime.yaml is a fallback,
# migrate with `config migrate`). diag volumes = /opt/msrtc/run/diag and
# /opt/msrtc/run/diag-capture.
# Capture-window control file (run as mediaservo, 0600):
#   docker compose --env-file .env exec --user mediaservo server sh -c \
#     'umask 077; printf "%s" "{\"v\":1,\"duration_secs\":60,\"note\":\"drill\"}" > /opt/msrtc/run/diag/capture-window.tmp && mv /opt/msrtc/run/diag/capture-window.tmp /opt/msrtc/run/diag/capture-window'
# Same-uid trust boundary: local bus + control files are not identity auth.
# Key rotation: delete /opt/msrtc/etc/diag-capture.key, rerun
# `<brand>-server init /opt/<brand>`, restart; old capture files become undecryptable.
# Bundles page (/bundles): admin+dispatcher list/status, admin-only download
# (signed ticket, audited, ordinary link; dispatcher download returns 403).
# Rollback: docker recreate with previous TAG or restore an older oxfile.toml.bak
# (cp run/oxfile.toml.bak run/oxfile.toml then restart); volumes untouched.

# Graceful stop (image STOPSIGNAL SIGINT; ~1s, exit 0)
docker compose --env-file .env stop
# Note: docker kill (SIGTERM/SIGKILL) does NOT stop the apps gracefully;
# prefer stop

# Restart / recreate
# (restart: unless-stopped is set in the compose file — after a host reboot
#  the stack returns automatically once docker.service is enabled)
docker compose --env-file .env restart
docker compose --env-file .env up -d        # recreate after a config change
```

## 7. Upgrade and Rollback

```bash
# Upgrade: the new SET is a sibling folder -> load its tar -> bump TAG in the
# CURRENT .env -> recreate
docker load -i ../msrtc-server-image-<new-tag>/msrtc-server-<new-tag>.tar
sed -i 's/^TAG=.*/TAG=<new-tag>/' .env
docker compose --env-file .env up -d
curl --noproxy '*' -f http://<IP>:8080/health
bash ./verify-deploy.sh              # FAIL here = you loaded the new tar but did not switch TAG
docker image prune -f               # optional: reclaim superseded image layers

# Rollback: load the previous SET (its own folder, marked SUPERSEDED) -> re-pin
# the old TAG in the CURRENT .env -> recreate (volumes untouched)
docker load -i ../msrtc-server-image-<old-tag>/msrtc-server-<old-tag>.tar
sed -i 's/^TAG=.*/TAG=<old-tag>/' .env
docker compose --env-file .env up -d
# verify-deploy.sh will FAIL after a correct rollback (its expected tag is the
# package in THIS folder) — that is not a rollback failure.
# admin login still works after rollback (the account table persists in the
# named volume)
```

> Artifact identity: `MANIFEST` carries two different facts. `image_revision` is
> the commit the **image** was built from; `git_sha`/`dirty` describe the tree
> the **packager** saw. If they differ, this tar predates that tree — rebuild
> from the final commit rather than shipping it.

> PSK note: upgrades/rollbacks never touch the volumes, so the signaling PSK
> only ever changes when the data volume is recreated (`down -v`, a
> volume/project rename, host migration) — pin `MEDIASERVO_PSK` in `.env` to
> make those events a no-op for the fleet (DEPLOY-MANUAL §5).

### 7.1 Emergency Volume Restore (data volume)

Restores accounts/secrets from a `msrtc_data.tar.gz` backup (created in §6):

```bash
docker compose --env-file .env down            # stop the stack first
docker run --rm --entrypoint sh \
  -v msrtc_data:/data -v "$PWD/backup:/backup" msrtc-server:<tag> \
  -c 'tar xzf /backup/msrtc_data.tar.gz -C /data'
docker compose --env-file .env up -d           # start, then verify an admin login
```

> Restoring rolls accounts AND secrets (PSK/JWT) back to the backup moment:
> devices re-enrolled or passwords rotated after that moment are lost.

## 8. Troubleshooting

| Symptom | Where to look |
|---|---|
| `ps` not healthy | `docker inspect` Health.Log; `tail run/logs/*.out.log`; is 8080 already taken? |
| Web page unreachable | check the 8080 mapping + firewall 8080/tcp; `curl :8080/health` |
| **Signaling fine, black screen / no media** | SFU media path broken: ① is `MEDIASERVO_SFU_ANNOUNCED_IP` client-reachable (mandatory on multi-NIC)? ② is 20000/udp allowed and mapped 1:1 (§4.1)? ③ firewall 20000/udp |
| admin login fails | was `MEDIASERVO_ADMIN_PASSWORD` set on first boot? container logs have the setup-token fallback |
| ssh unreachable | was a public key delivered to `etc/ssh/authorized_keys` (WARN in logs)? is `SSH_PORT` right? |
| **After a volume re-init, the UI shows 401s and admin WS closes** | expected: a fresh etc volume re-runs init and rotates the JWT secret — the browser's old token is invalid. Clear site data (or log out) and sign in again with MEDIASERVO_ADMIN_PASSWORD |
| Container won't start | `docker compose ... logs`; port conflicts (8080/9800/2222); disk full |
| Console shows `/weaknet/v1/capabilities 502` | expected in production: the image ships no weaknet app; the Caddyfile route is a known no-op (console noise only, no impact) |
| startup log shows **"dev placeholder accounts active"** | a dev-only toggle is enabled (`MEDIASERVO_ALLOW_DEV_CREDENTIALS`) or dev accounts were mounted into the etc volume — production MUST unset it and use the admin bootstrap instead (DEPLOY-MANUAL §5) |
| **All hosts/vehicles fail signaling (401) after a redeploy** | the data volume was recreated without a pinned PSK — recover: put the old PSK into `.env` as `MEDIASERVO_PSK`, then `down -v && up -d` (or pre-seed the volume); see DEPLOY-MANUAL §5 |
| Data lost / secrets changed | are the `etc`/`recordings`/`run/logs`/`run/diag`/`run/diag-capture` volumes mounted (§4)? no volumes = regenerated on every recreate |

## 9. First-Install Essentials (details + per-distro recipes: DEPLOY-MANUAL §1-§2, Appendix A)

- **docker-ce 20.10+ / compose v2 / systemd** — any mainstream distro; install
  recipes (CentOS 8 vault / Rocky / Alma / RHEL / Ubuntu / Debian) live in
  DEPLOY-MANUAL Appendix A.
- **UDP kernel params, firewall ports, LSM notes** (SELinux / AppArmor): see
  DEPLOY-MANUAL §2 (distro-neutral core) and Appendix A (distro specifics).

## 10. Credentials and Security

- **admin password**: `MEDIASERVO_ADMIN_PASSWORD` in `.env` only bootstraps
  the first boot; rotate it via the admin UI after handover (the old value no
  longer affects existing accounts). After handover, remove or comment out
  `MEDIASERVO_ADMIN_PASSWORD` in `.env` — it serves no purpose past first
  boot and there is no reason to keep the plaintext around.
- **ssh**: key-only (password login disabled), user `mediaservo` (root
  disabled). Host keys + `authorized_keys` live in the etc volume (**never
  baked into the image**). Public-key delivery and login-verification steps:
  **see DEPLOY-MANUAL.md §5** (single source — the drill-tested commands live there).

## 11. Command Cheat Card

```bash
sha256sum -c SHA256SUMS                          # reconcile
docker load -i msrtc-server-<tag>.tar            # load
cp .env.example .env && vi .env                  # configure
docker compose --env-file .env up -d             # start
docker compose --env-file .env ps                # status
bash ./verify-deploy.sh                          # running build == this package?
curl --noproxy '*' -f http://<IP>:8080/health    # health
docker compose --env-file .env exec server sh -c 'tail -50 /opt/msrtc/run/logs/*.out.log'  # logs
docker compose --env-file .env stop              # graceful stop
docker compose --env-file .env up -d             # recreate after upgrade/rollback (bump TAG first)
```

---

**Escalation path**: site ops → collect `run/logs/*.out.log` + `docker
inspect` output + `docker compose config` result → hand to the delivering
engineering team. Do **not** edit files inside the container on site (change
configuration via the admin UI, or edit inside the volume and recreate).

## Host FrameBus token ACL operations (troubleshoot and repair)

- Checks: `msrtc-host link check <dir>` and `msrtc-host doctor <dir>` validate
  signing-key permissions, consumer tokens, and roster-referenced token ACL
  freshness. Stale/invalid roster tokens are FAIL and print `msrtc-host token
  renew <dir>`; unreferenced `etc/link/*.token` files are WARN only and do not
  block startup.
- Repair: stop the host, then `msrtc-host doctor --fix <dir>` (repairs only
  roster-referenced tokens; backs up `etc/link` to `etc/link.bak-<UTC>` with
  directory 0700 and files 0600; preserves remaining TTL for valid tokens;
  restores all originals if a write fails), then start the host. `doctor --fix`
  refuses while the instance is running or its running state cannot be
  confirmed; use `msrtc-host stop <dir>` first. Restart is required because
  running processes load tokens once at startup; `token renew` prints this
  reminder.
- Troubleshooting symptoms: Monitor “Select streams” empty / Web UI cannot play
  and server `/api/admin/sfu/stats` shows zero video producers with streamer
  logs `subscribe video/raw/<id> failed ... allowed: camera/...` or
  `version mismatch ... required wire.major=1`; capturer logs repeating
  `publish v1 failed` / `ACL deny publish` and high CPU (`ACL deny publish`
  log flood). `token renew` backs up and upgrades old v0-only capabilities to
  `[0,1]` while preserving ACL/TTL. Modern streamer/capturer exit non-zero with
  a single `token renew` hint instead of retrying without bound. After repair
  verify `link check` passes and server `list_producers` shows the stream
  producer.
- Backup hygiene: `etc/link.bak-*` and `signing.pem` contain credentials/private
  keys; keep them owner-only (0700/0600), do not commit them, and delete old
  backups after verification.

## On-demand publishing operations (troubleshoot and rollback)

- Day-2 state observation: `/api/admin/sfu/stats` fields `producer_exists`,
  `transport_state` (`connected`|`unknown`), `rtp_packets_total`, `rtp_bytes_total`,
  `consume_recv_us`, `demand_observed_state`
  (`dormant`|`activating`|`streaming`|`draining`), `dormant_ack_ts_us`, plus
  host-streamer `ON_DEMAND_STATE` stderr lines (state_generation, first_idr_ts_us).
- Troubleshoot: no media while on_demand -> verify a consumer exists and that
  the host negotiated v5; slow first frame -> check requestKeyFrame and
  keyFramesEncoded; stream still always after upgrade -> stale oxfile/command or
  old server negotiated<5. rollback: switch publish_mode back to always,
  restart the stream, and redeploy previous server if needed.

## Server Foxglove bridge operations (troubleshoot and rollback)

- Observe `server-diag` startup summary `foxglove_bridge=disabled|ws://...|failed: ...`.
  Default server bridge exposes 7 operational channels; audit/cred/room replay
  need `diag.foxglove_bridge_channels` opt-in and are unadvertised by default.
- Troubleshoot: cannot connect -> confirm `diag.enabled: true` and bridge
  `enabled: true`, loopback vs trusted LAN bind, and container port exposure;
  missing sensitive channel -> set its opt-in flag and restart server-diag;
  bad config -> fix `diag.foxglove_bridge` (server validate/apply rejects it;
  direct server-diag records with `failed: invalid config`).
- Rollback: set `foxglove_bridge.enabled: false` (and opt-in flags false) in
  `server.yaml`, restart server-diag; no MCAP recorder format changes.
- Agent remote debug (local-mcap MCP): use loopback bridge + SSH local forward
  (`ssh -N -L 127.0.0.1:18765:127.0.0.1:8765 -p 2222 mediaservo@<server>`) and
  set `MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS=server=ws://127.0.0.1:18765` before
  starting the MCP server (multi-target: comma-separated `name=url`; only
  loopback URLs accepted; restart MCP after env changes). Cross-host targets
  use one forward per target (`ProxyJump` if needed); never expose the bridge
  on a non-loopback bind just for agent access. The local forwarded port is
  reachable by local users/processes: use on a single-user trusted host or an
  isolated environment.
- Forensics slices: `scp`/`sftp` (no `rsync` in the runtime image) only sealed
  `.mcap` files for the needed window into a private cache (`0700` dirs, `0600`
  files) and add it via `MEDIASERVO_MCAP_ROOTS`; never copy `.tmp`; clean the
  cache per retention policy. Do not read live logs from `.tmp`.
- Host-side enable/disable is a struct-tier change: stop → apply/restart diag
  in a maintenance window (interrupts diag-related processes); rollback =
  `enabled: false` then apply/restart. Host live e2e:
  `bash scripts/e2e-foxglove-live-mcp.sh` (full gate) plus
  `scripts/e2e-foxglove-bridge.sh`; MCP live selftest runs in the quick
  `mcp mcap selftest` gate.
