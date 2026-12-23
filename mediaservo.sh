#!/usr/bin/env bash
# mediaservo.sh — MediaServo CLI thin shell (Linux/macOS)
# Duties: ① detect pixi (prompt bootstrap if missing) ② activate the environment ③ forward to the CLI
# Usage: ./mediaservo.sh <cmd> [-h]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=scripts/version-lib.sh
. "$ROOT/scripts/version-lib.sh"

# Retired escape hatch (J1, 2026-12-01): the headless profile is gone, so a viewer
# either has the X11 driver or is not built. Keep the name recognized so old scripts
# get one explanation instead of silently changing nothing.
if [ "${MEDIASERVO_ALLOW_HEADLESS_VIEWER:-0}" = 1 ]; then
    echo "WARN: MEDIASERVO_ALLOW_HEADLESS_VIEWER is retired (J1) — there is no headless profile; the viewer is built with the desktop SDL or skipped with a WARN" >&2
    unset MEDIASERVO_ALLOW_HEADLESS_VIEWER
fi

# v2: unified pixi detection — prefer command -v, fall back to ~/.pixi/bin (exports PIXI_BIN for pixi-shell)
if command -v pixi >/dev/null 2>&1; then
    PIXI_BIN="$(command -v pixi)"
    export PIXI_BIN
elif [ -x "$HOME/.pixi/bin/pixi" ]; then
    export PIXI_BIN="$HOME/.pixi/bin/pixi"
elif [ "${MEDIASERVO_NO_PIXI:-}" = 1 ]; then
    # container-builder bypass (container-build-rework B1/P2-C1): the builder
    # image provides the equivalent toolchain natively — no pixi, no activation.
    export MEDIASERVO_NO_PIXI=1
else
    echo "pixi not installed — run first: source bootstrap.sh" >&2
    exit 1
fi

# -h/--help/version: skip pixi activation (review H1: the activation banner pollutes -h output — 8-line banner before usage)
case "${1:-}" in
    -h|--help)
        # SR6 batch-beta-2: -h moved off the retired python argparse (static text
        # before activation — the banner-free -h duty from review H1 survives).
        cat <<'HEOF'
usage: mediaservo [-h] <verb> [...]

MediaServo unified build CLI (native = bare metal, compose = containers).
Run 'mediaservo <verb> -h' for a verb's full flags; 'mediaservo help sdk' for the SDK surface.

Build:
  build <target> [flags]     one target: all|web|host|server|client|bindings|sdk|
                             example|gui-deps|image (default all; see 'build -h')
  build image <prod|dev>     container image: prod=tree-packaged server,
                             dev=native toolchain (see 'build image -h')
  build:deploy <target>      build then deploy in one step

Release:
  package <target>           release tarball: host|server|sdk-field|sdk-client|sdk|
                             image (offline site artifact set); requires an RC
                             workspace version X.Y.Z-rc.N (see 'package -h')
  deploy <target>            install a built tree: bindings|host|server|sdk

Observe:
  list example               example names per band (cxx|rs|py)
  status | logs              read-only probes (native or compose)
  doctor | version           diagnosis (always exit 0) / workspace version

Containers:
  up | down                  compose face (prod tree stack; dev = dev up|down|ssh)
  exec | ps | data           container exec, process list, managed data

Develop:
  dev up|down|ssh|web        ssh-resident dev container (R5); web = vite lane
  test | e2e <suite>         workspace test run / end-to-end lane
  config show|validate|set   resolved configuration

Agent tooling (standalone; same generator the parent shell wraps):
  agents <sync|check|status> materialize/verify host layers from .agents/
  mcp <status|setup|sync|index|pins>  MCP server registry

Housekeeping:
  clean [--logs] [--dry-run] build-tree clean; clean sdk [--keep N | --all] SDK version tree

Instance commands are not shell verbs -- run them inside a prefix:
  <prefix>/bin/<brand>-server init|start|stop|restart|status|doctor
  (typing start|stop|restart|run here prints this pointer and exits 2)

Examples:
  ./mediaservo.sh build server                  # assemble out/ (bin/etc/web)
  ./mediaservo.sh deploy server --prefix <X>    # cmake install rows
  ./mediaservo.sh build image prod              # tree-packaged prod image
  ./mediaservo.sh package host --release        # RC-host package (version must be X.Y.Z-rc.N)
  ./mediaservo.sh package image --dist dist/    # offline site artifact set
  ./mediaservo.sh build image dev && ./mediaservo.sh dev up   # dev container
  ./mediaservo.sh build gui-deps [--provider pixi]

Exit codes: 0 success | 1 not running / target missing | 2 bad args
HEOF
        exit 0
        ;;
    version)
        # SR6 batch-1 (bash-owned): was a python float literal (0.1.0 — C43 drift
        # caught at retirement). Single source = root Cargo.toml [workspace.package].
        sed -n '/\[workspace.package\]/,/^\[/p' "$ROOT/Cargo.toml" | sed -n 's/^version *= *"\(.*\)"/\1/p' | head -1
        exit 0
        ;;
    agents)
        # Untracked host projections are built here; cwd pinned so the default
        # --source/--target-root land on the repo even when called from elsewhere.
        shift || true
        cd "$ROOT" || exit 2
        exec python3 scripts/agents/cli.py "$@"
        ;;
    mcp)
        shift || true
        MCP_CMD="${1:-status}"
        shift || true
        case "$MCP_CMD" in
            status|setup|sync|index)
                [ "$#" -eq 0 ] || { echo "mcp: unexpected extra arguments: $*" >&2; exit 2; }
                cd "$ROOT" || exit 2
                exec python3 scripts/agents/mcp_cli.py "$MCP_CMD" ;;
            pins)
                [ "$#" -eq 0 ] || { echo "mcp: unexpected extra arguments: $*" >&2; exit 2; }
                exec cat "$ROOT/scripts/agents/mcp-servers.json" ;;
            *) echo "mcp: status|setup|sync|index|pins" >&2; exit 2 ;;
        esac
        ;;
esac
if [ "${MEDIASERVO_NO_PIXI:-}" != 1 ]; then
    source "$ROOT/scripts/pixi-shell.sh"   # activate (same process, PATH/LIBCLANG injection)
fi

# =============================================================================
# SR6 batch-1 -- compose face + dev, bash-owned (moved out of mediaservo_cli.py
# one-leg-one-owner style; flags/output mirror the retired python exactly).
# Python keeps its read-probe compose uses (status/logs/clean) until those legs'
# own batches retire them. MEDIASERVO_DRY_RUN=1 echoes the final command instead
# of executing (verb-matrix hook; production default off).
# =============================================================================
_msvc_run() { echo "$ $*"; if [ "${MEDIASERVO_DRY_RUN:-0}" = 1 ]; then return 0; fi; "$@"; }
_ms_image_brand() {
    # Image-brand resolution (container-build-rework, R15 dual-mode): parent-shell
    # env (the parent shell injects MEDIASERVO_BRAND) > derived from the assembled
    # out/server/bin tree (the deploy face's _ms_derive_brand_server hunt,
    # inlined here because that function is defined below the early compose/dev
    # case block which runs before the parser reaches it) > upstream mediaservo.
    # Consequence: standalone MediaServo emits mediaservo-* images; a branded
    # parent workspace (a branded parent) emits <brand>-* — same literal either way.
    if [ -n "${MEDIASERVO_BRAND:-}" ]; then echo "$MEDIASERVO_BRAND"; return 0; fi
    local d="${MSRTC_OUT_ROOT:-$ROOT/out}/server/bin" f
    for f in $(ls -1 "$d" 2>/dev/null | sort); do
        case "$f" in
            mediaservo-server) continue ;;
            *-server) echo "${f%-server}"; return 0 ;;
        esac
    done
    echo mediaservo
}
_msvc_compose_file() {
    # Single-stack post-rework: the only compose file is the prod tree-image
    # docker-compose.yml (dev = the `dev` verb group; the legacy build-based
    # docker-compose.dev.yml retired with the embedded line, R5 window closed).
    # The env argument is kept for call-site stability and is now vestigial.
    echo docker-compose.yml
}
_msvc_announced_ips() {
    local out
    out=$(ip -o -4 addr show 2>/dev/null | awk '{print $2, $4}' || true)
    if [ -n "$out" ]; then
        while read -r iface ip; do
            case "$iface" in lo|docker*|br-*|veth*|virbr*) continue ;; esac
            ip=${ip%%/*}
            case "$ip" in 127.*) continue ;; esac
            echo "$ip"
        done <<< "$out"
    else
        hostname -I 2>/dev/null | tr ' ' '\n' | sed '/^$/d'   # portable multi-IP fallback when the platform announce probe is unavailable
    fi | awk '!seen[$0]++'
}
_msvc_compose_env() {  # PIT-79: guarantee MEDIASERVO_SFU_ANNOUNCED_IP has a value
    local announced="${1:-}" ips
    if [ -n "$announced" ]; then
        export MEDIASERVO_SFU_ANNOUNCED_IP="$announced"
    elif [ -z "${MEDIASERVO_SFU_ANNOUNCED_IP:-}" ]; then
        ips=$(_msvc_announced_ips | paste -sd, -)
        if [ -n "$ips" ]; then
            export MEDIASERVO_SFU_ANNOUNCED_IP="$ips"
            echo "MEDIASERVO_SFU_ANNOUNCED_IP auto-detected: $ips"
        fi
    fi
}
_msvc_detect_env() {  # dev|prod via the running container's compose config_files label
    local cfg
    if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx mediaservo-server-1; then
        cfg=$(docker inspect mediaservo-server-1 --format '{{index .Config.Labels "com.docker.compose.project.config_files"}}' 2>/dev/null || true)
        case "$cfg" in
            *docker-compose.yml*) case "$cfg" in *dev*) ;; *) echo prod; return ;; esac ;;
        esac
    fi
    echo prod   # single compose stack post-rework (legacy dev fallback retired)
}
case "${1:-}" in
    up)
        shift
        svc=server; env=prod; build=0; announced=""; pos=0
        while [ $# -gt 0 ]; do
            case "$1" in
                --env) env="${2:?--env needs a value}"; shift 2 ;;
                --build) build=1; shift ;;
                --announced-ip) announced="${2:?--announced-ip needs a value}"; shift 2 ;;
                -*) echo "up: unknown flag $1" >&2; exit 2 ;;
                *) pos=$((pos+1)); [ $pos -eq 1 ] && svc="$1" || { echo "up: unexpected extra arg: $1" >&2; exit 2; }; shift ;;
            esac
        done
        case "$env" in
            prod) ;;
            dev) echo "up: --env dev retired (R5 window closed) — dev workflow = 'mediaservo dev up' (ssh-resident builder container)" >&2; exit 2 ;;
            *) echo "up: --env must be prod (got $env)" >&2; exit 2 ;;
        esac
        if [ "$build" = 1 ]; then echo "up: --build retired — the prod stack is image-only (no build: in docker-compose.yml); build it first: mediaservo build image prod" >&2; exit 2; fi
        _msvc_compose_env "$announced"
        cmd=(docker compose -f "$(_msvc_compose_file "$env")" up)
        cmd+=(-d "$svc")
        _msvc_run "${cmd[@]}"
        exit $?
        ;;
    down)
        shift
        env=""
        while [ $# -gt 0 ]; do
            case "$1" in
                --env) env="${2:?--env needs a value}"; shift 2 ;;
                *) echo "down: unexpected arg $1" >&2; exit 2 ;;
            esac
        done
        if [ -z "$env" ]; then env=$(_msvc_detect_env); echo "down: detected environment $env"; fi
        case "$env" in
            prod) ;;
            dev) echo "down: --env dev retired (R5 window closed) — dev workflow = 'mediaservo dev down'" >&2; exit 2 ;;
            *) echo "down: --env must be prod" >&2; exit 2 ;;
        esac
        _msvc_run docker compose -f "$(_msvc_compose_file "$env")" down
        exit $?
        ;;
    ps)
        shift
        env=prod
        while [ $# -gt 0 ]; do
            case "$1" in
                --env) env="${2:?--env needs a value}"; shift 2 ;;
                *) echo "ps: unexpected arg $1" >&2; exit 2 ;;
            esac
        done
        _msvc_run docker compose -f "$(_msvc_compose_file "$env")" ps || true   # read-only probe: failure must not fail the shell (status is informational)
        exit 0
        ;;
    exec)
        shift
        [ $# -ge 1 ] || { echo "Usage: mediaservo exec <svc> -- <cmd>" >&2; exit 2; }
        svc="$1"; shift
        [ "${1:-}" = "--" ] && shift
        [ $# -ge 1 ] || { echo "Usage: mediaservo exec <svc> -- <cmd>" >&2; exit 2; }
        _msvc_run docker compose -f "$(_msvc_compose_file prod)" exec -T "$svc" "$@"   # dev container = 'mediaservo dev ssh'
        exit $?
        ;;
    data)
        shift
        sub="${1:-}"; [ $# -gt 0 ] && shift
        # B3.6 (container-build-rework): volumes discovered by the compose project
        # label (brand-derived, robust to key names / -p overrides); backup tars
        # via the PROD IMAGE itself (--entrypoint sh) — the alpine pull is gone
        # (unreachable on restricted offline sites; the prod image is already
        # loaded there). data restore stays deferred (rollback = image+config).
        _ms_data_brand="${MEDIASERVO_BRAND:-mediaservo}"
        _ms_data_vols() { docker volume ls -q --filter "label=com.docker.compose.project=${_ms_data_brand}"; }
        case "$sub" in
            inspect) _msvc_run docker volume ls --format '{{.Name}} {{.Mountpoint}}' --filter "label=com.docker.compose.project=${_ms_data_brand}" ;;
            backup)
                target="${1:-backup}"
                mkdir -p "$target"; abs=$(cd "$target" && pwd)
                img=$(docker inspect "${_ms_data_brand}-server-1" --format '{{.Config.Image}}' 2>/dev/null || true)
                [ -n "$img" ] || img="${_ms_data_brand}-server:${TAG:-latest}"
                docker image inspect "$img" >/dev/null 2>&1 || { echo "Error: backup needs the prod image $img (load it first — no alpine fallback)" >&2; exit 1; }
                vols=$(_ms_data_vols)
                [ -n "$vols" ] || { echo "Error: no volumes for project '${_ms_data_brand}' — is the stack up?" >&2; exit 1; }
                for vol in $vols; do
                    _msvc_run docker run --rm --entrypoint sh -v "${vol}:/data:ro" -v "${abs}:/backup" "$img" -c "tar czf /backup/${vol}.tar.gz -C /data ."
                    echo "backed up ${vol} → ${abs}/${vol}.tar.gz"
                done
                ;;
            reset)
                [ "${1:-}" = "--force" ] || { read -r -p "reset all volumes of project '${_ms_data_brand}' (delete all data)? [y/N] " ans
                    [ "$ans" = y ] || [ "$ans" = Y ] || { echo cancelled; exit 0; }; }
                _msvc_run docker compose -f docker-compose.yml down
                vols=$(_ms_data_vols)
                [ -n "$vols" ] && _msvc_run docker volume rm $vols
                echo "volumes deleted — \`docker compose --env-file .env up -d\` re-initializes (keys regenerated)"
                ;;
            *) echo "data: expected backup|reset|inspect (got '${sub:-}')" >&2; exit 2 ;;
        esac
        exit $?
        ;;
    dev)
        # B4 (container-build-rework R5): ssh-resident dev container verb group
        # (absorbs the legacy vite-only `dev web`). up/down/ssh manage a resident
        # builder container (native toolchain, no pixi inside) with the workspace
        # bind-mounted; web = the vite hot-reload lane.
        shift
        sub="${1:-}"; [ $# -gt 0 ] && shift
        DEV_NAME="${DEV_NAME:-$(_ms_image_brand)-dev}"
        DEV_SSH_PORT="${DEV_SSH_PORT:-2222}"
        # builder tag = _ms_image_brand resolution + generation v1 (three-point
        # contract: build image dev / docker/server/Dockerfile FROM / this default).
        DEV_IMAGE="${DEV_IMAGE:-$(_ms_image_brand)-builder:v1}"
        case "$sub" in
            -h|--help)
                cat <<'DVEOF'
usage: mediaservo dev <up|down|ssh|web> [...]

ssh-resident dev container (R5; builder image = native toolchain, no pixi
inside). The workspace root is bind-mounted at /workspace (MediaServo lives
at /workspace/3rdparty/MediaServo); dev user uid 1000, key-only ssh.
  up      start resident builder (sshd -D), inject ~/.ssh pubkey
  down    stop + remove the resident container
  ssh [-- cmd]   ssh into the container (key auth)
  web [-- args]  vite dev server (hot reload; absorbed legacy dev web)
Env: DEV_NAME (<brand>-dev), DEV_SSH_PORT (2222), DEV_IMAGE (<brand>-builder:v1),
     DEV_PUBKEY (default ~/.ssh/id_ed25519.pub, fallback id_rsa.pub).
DVEOF
                exit 0 ;;
            up)
                command -v docker >/dev/null 2>&1 || { echo "ERROR: docker not found — install docker and start the daemon" >&2; exit 1; }
                docker image inspect "$DEV_IMAGE" >/dev/null 2>&1 || { echo "ERROR: dev image $DEV_IMAGE absent — run 'build image dev' first" >&2; exit 1; }
                key="${DEV_PUBKEY:-$HOME/.ssh/id_ed25519.pub}"
                [ -f "$key" ] || key="$HOME/.ssh/id_rsa.pub"
                karg=(); [ -f "$key" ] && karg=(-v "$key:/home/dev/.ssh/authorized_keys:ro")
                [ -f "$key" ] || echo "WARN: no ssh pubkey (~/.ssh/id_ed25519.pub|id_rsa.pub) — dev ssh refuses login until a key is injected" >&2
                docker rm -f "$DEV_NAME" >/dev/null 2>&1 || true
                wsroot="$(cd "$ROOT/../.." && pwd)"
                echo "\$ docker run -d --name $DEV_NAME -p $DEV_SSH_PORT:22 -v $wsroot:/workspace ${karg[*]:-} $DEV_IMAGE"
                docker run -d --name "$DEV_NAME" -p "$DEV_SSH_PORT:22" \
                    -v "$wsroot:/workspace" "${karg[@]}" "$DEV_IMAGE" >/dev/null || exit $?
                docker exec "$DEV_NAME" chown dev:dev /home/dev/.ssh/authorized_keys 2>/dev/null || true
                echo "dev container $DEV_NAME up — ssh: mediaservo dev ssh (port $DEV_SSH_PORT); repo: /workspace/3rdparty/MediaServo"
                exit 0 ;;
            down)
                docker rm -f "$DEV_NAME" >/dev/null 2>&1 && echo "dev container $DEV_NAME removed" || echo "dev container $DEV_NAME not running"
                exit 0 ;;
            ssh)
                [ "${1:-}" = "--" ] && shift
                ssh -p "$DEV_SSH_PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null dev@127.0.0.1 "$@"
                exit $? ;;
            web)
                [ "${1:-}" = "--" ] && shift
                command -v pnpm >/dev/null 2>&1 || { echo "ERROR: missing dependency 'pnpm' — dev web needs it (www is a pnpm workspace, or run manually: cd www && pnpm dev)" >&2; exit 1; }
                cd "$ROOT/www" && _msvc_run pnpm dev "$@"
                exit $? ;;
            *) echo "dev: expected up|down|ssh|web (got '${sub:-}')" >&2; exit 2 ;;
        esac
        ;;
esac

# oxmgr provisioning is single-sourced in the parent shell (B6, O-1
# adjudicated revision) — this shell no longer injects anything. Standalone
# (S-mode) runs rely on PATH self-install: the deploy face resolves via the
# cmake find_program chain (DeployTargets: PATH -> ~/.local/bin ->
# ~/.cache/oxmgr/*, fail-loud FATAL), the package face via _msvc_oxmgr_resolve
# below.

# =============================================================================
# SR6 batch-alpha (P2) -- ops read-probe family, bash-owned (same
# one-leg-one-owner route as batch-1; flags and output shapes mirror the
# retired python exactly; MEDIASERVO_DRY_RUN honored on command legs). The
# guidance arms (_msvc_hint_host/_msvc_hint_server) retired with the run
# plane (B7): instance commands surface at the instance, probes stay read-only.
# ============================================================================

# =============================================================================
# SR6 batch-beta-1 -- deploy host/server shell legs. Helpers were inline in the
# bindings arm (SR6 P2); hoisted to shared scope so every deploy leg rides the
# same exact-path occupancy predicate (PIT-166). Doctrine: the driver only
# orchestrates (guards/brand/stop-first release/cmake invocation/oxmgr vendor/
# managed-binary init/env.sh) — stateful oxfile/Caddyfile merge lives in the
# binary's init [bF3], delivery layout lives in MediaServoAppTree.cmake rows.
# =============================================================================
_ms_pids_using() {
    # exact-path occupancy predicate (was python _pids_using: fd symlinks + exe
    # mmap, no basename/cmdline fuzzy match — PIT-166 multi-instance rule)
    local t p f r
    t=$(realpath -- "$1" 2>/dev/null) || return 0
    if [ -n "$t" ]; then
        for p in /proc/[0-9]*; do
            if [ -d "$p/fd" ]; then
                for f in "$p"/fd/*; do
                    r=$(readlink -- "$f" 2>/dev/null) || r=""
                    if [ "$r" = "$t" ]; then basename "$p"; break; fi
                done
            fi
            r=$(readlink -- "$p/exe" 2>/dev/null) || r=""
            if [ "$r" = "$t" ]; then basename "$p"; fi
        done | sort -u
    fi
    return 0
}
_msvc_kill_using() {
    local pid
    for pid in $(_ms_pids_using "$1"); do
        if kill "$pid" 2>/dev/null; then echo "  killed occupying process $pid"; fi
    done
    sleep 1
    return 0
}

# _ms_deploy_via_target <target-suffix> <profile> [VAR=VAL ...] — P2d-2 forwarder:
# re-configures the dedicated deploy binaryDir with the caller's overrides, then
# drives the same custom target the IDE button uses. One implementation for all
# three faces (U5). B4/B5 (user-adjudicated A both): every suffix drives the
# body directly — single-pass, button-identical. Registration configure keeps
# the configure-time AppTree hunt OFF (explicit empty APP_TREE: cache-sticky
# residue from a previous body run self-fires the hunt before artifacts exist,
# PIT-189); the body's own configure re-activates AppTree with the fresh-goods
# artifacts present. The fa48b38 two-phase bin-build lane is retired: it was
# CLI-private choreography (the IDE button never ran it), its isolated
# .cargo-target duplicated what the body's fresh-goods leg builds, and its
# env path missed the MESON/MESON_ARGS unset that every other cargo driver
# carries — conda gcc activation exports MESON_ARGS=-Dbuildtype=release,
# which collides with mediasoup-sys's own --buildtype and panics the worker
# build (pixi.toml build-server-native precedent; measured 2026-11-06, the
# initially suspected memory-pressure theory superseded by this root cause).
# The identity self-check rode that lane and dies with it (button parity; the
# body's guard sequence keeps the single-writer proof).
_ms_deploy_via_target() {
    local suffix="$1" profile="$2"; shift 2
    local cmake_bin="${CMAKE_BIN:-$ROOT/.pixi/envs/default/bin/cmake}"
    # NO ambient fallback: a system cmake here runs the lanes cargo under the
    # ambient (possibly non-pixi) toolchain and has produced corrupted main-bin
    # copies (measured: e2e shell without pixi on PATH -> cp-branded byte-copy
    # at target/debug/mediaservo-host). Fail with the activation hint instead.
    if [ ! -x "$cmake_bin" ]; then
        echo "Error: deploy target face needs the pixi cmake ($cmake_bin not found — run via the parent shell / mediaservo.sh which activate pixi, or export CMAKE_BIN)" >&2
        return 2
    fi
    # T6 (adjudication 42=A): fail in seconds, not after the goods build. The
    # probe MUST be /usr/bin/g++ — that is the exact compiler the goods leg
    # injects (CC/CXX in MediaServoDeployTargets.cmake). Probing CMake's
    # CMAKE_CXX_COMPILER here would test conda's gcc 14 instead and always pass
    # (PIT-312: check compiler != build compiler means a permanently green check).
    # host only: server needs no C++20 today (mediasoup ships its own toolchain).
    if [ "$suffix" = host ]; then
        if ! _ms_cxx20_probe; then
            _ms_cxx20_hint
            return 1
        fi
    fi
    # J4: the viewer rides along when supply exists; a missing one is a WARN, not a
    # blocker (the console/TUI tools have no GUI deps and still ship).
    if [ "$suffix" = bindings ] || [ "$suffix" = host ]; then
        local _rel=0
        case "$profile" in 1|Release|release) _rel=1 ;; esac
        _ms_ensure_viewer "$_rel" || return 1
    fi
    local -a extra=()
    for kv in "$@"; do extra+=("-D$kv"); done
    # SHARE_CARGO_TARGET keeps the deploy-target resolver on the shared cargo
    # target dir (not the lanes-only .cargo-target) so fresh goods match AppTree.
    local -a gates=(-DMEDIASERVO_BUILD_CRATES_LANES=ON -DMEDIASERVO_SHARE_CARGO_TARGET=ON)
    [ "$suffix" = bindings ] && gates=(-DMEDIASERVO_BUILD_BINDINGS=ON)
    "$cmake_bin" -S "$ROOT" -B "$ROOT/build/deploy-$suffix" \
        "${gates[@]}" -DMEDIASERVO_APP_TREE= \
        -DMEDIASERVO_DEPLOY_PROFILE="$profile" \
        -DMEDIASERVO_BRAND="${MEDIASERVO_BRAND:-}" "${extra[@]}" >&2 || return $?
    "$cmake_bin" --build "$ROOT/build/deploy-$suffix" \
        --target "mediaservo-deploy-$suffix" || return $?
    # B5 review follow-up (warn-only): the retired two-phase identity self-check
    # was the only detector for a fingerprint-fresh foreign byte-copy at target/
    # (invisible to cargo's incremental rebuild, which the body's fresh-goods leg
    # would then deploy). Visibility restored without resurrecting the lane; the
    # IDE button never had this probe, so CLI-only + warn-only is parity-safe.
    # Shape check, not content check: the version brand resolves as runtime env >
    # compile-time option_env bake > default (brand.rs D252 family), and the two
    # faces print differently — host prints a bare "<brand> <semver>" while
    # server prints "<brand>-server <semver>" (verified on-tree 2026-11-06), so
    # anchoring on the suffix would false-alarm every host deploy. Accept any
    # product token followed by a semantic version; a foreign binary's version
    # output will not coincidentally match that shape.
    if [ "$suffix" != bindings ]; then
        local main_bin _ms_probe_lib _ms_probe_env
        main_bin="$(_ms_cargo_target_base)/$(echo "$profile" | tr 'A-Z' 'a-z')/mediaservo-$suffix"
        # The probe must run where the binary can actually START: it links the
        # toolchain's libstdc++ (needs GLIBCXX_3.4.29+), and a shell without
        # LD_LIBRARY_PATH resolves the older system copy, so the binary dies with
        # "version `GLIBCXX_3.4.29' not found" on stderr. The 2>/dev/null below
        # swallowed that, turning a missing library into a byte-copy warning
        # (measured 2026-12-09 on the build:deploy path).
        _ms_probe_lib="$ROOT/.pixi/envs/default/lib"
        [ -d "$_ms_probe_lib" ] || _ms_probe_lib=""
        if [ -n "$_ms_probe_lib" ]; then
            _ms_probe_env="LD_LIBRARY_PATH=${_ms_probe_lib}${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH:-}}"
        else
            _ms_probe_env="LD_LIBRARY_PATH=${LD_LIBRARY_PATH:-}"
        fi
        if [ -x "$main_bin" ] && ! env -u MEDIASERVO_BRAND "$_ms_probe_env" "$main_bin" version 2>/dev/null \
            | ms_version_probe_stdout_ok; then
            echo "Warning: $main_bin version output anomalous — possible foreign byte-copy riding this deploy" >&2
            # Show what the probe actually saw, so a library gap is not mistaken
            # for a foreign binary again.
            echo "  probe stderr: $(env -u MEDIASERVO_BRAND "$_ms_probe_env" "$main_bin" version 2>&1 >/dev/null | head -1)" >&2
        fi
    fi
}


_msvc_oxmgr_resolve() {
    # vendor hunt (D-H13 hard gate, python _resolve_oxmgr_or_die parity):
    # PATH -> ~/.cache/oxmgr reclaim -> fail. Sets MS_OXMGR_SRC. PATH normally
    # comes from the parent shell's injection (P mode) or a user install
    # (S mode) — the CLI itself no longer injects anything (B6).
    local role=${1:-} c
    MS_OXMGR_SRC=$(command -v oxmgr || true)
    if [ -z "$MS_OXMGR_SRC" ]; then
        c=$(ls -1d "$HOME"/.cache/oxmgr/oxmgr-v*/oxmgr 2>/dev/null | sort -r | head -1) || c=""
        if [ -n "$c" ]; then
            echo "  oxmgr: not found in PATH, reclaiming local cache $c"
            MS_OXMGR_SRC=$c
        fi
    fi
    if [ -z "$MS_OXMGR_SRC" ]; then
        echo "Error: oxmgr found in neither PATH nor ~/.cache/oxmgr — deploy ${role} must package the process manager (a hard runtime dependency of start/stop). Install: download the prebuilt Rust binary from GitHub Releases (with sha256/asc verification, https://github.com/Vladimir-Urik/OxMgr/releases),or build oxmgr-src and place it in ~/.local/bin, then re-run deploy" >&2
        exit 2
    fi
}
_ms_derive_brand_server() {
    # first sorted *-server hit minus the upstream name (python _derive_brand_server parity)
    local d=$1 f
    for f in $(ls -1 "$d" 2>/dev/null | sort); do
        case "$f" in
            mediaservo-server) continue ;;
            *-server) echo "${f%"-server"}"; return 0 ;;
        esac
    done
    return 0
}
_msvc_app_install() {
    # app delivery layout via cmake/MediaServoAppTree.cmake install rules (python
    # _cmake_app_install parity). Configure RE-RUNS every invocation — the source-
    # existence hunts are configure-time truth, never frozen by a stale cache
    # (PIT-189). Dedicated binaryDir: app cache vars must not pollute the preset
    # default tree (fresh-clone IDE regression guard). Deploy landing mode = empty
    # MEDIASERVO_APP_STAGING. ETXTBSY survivors die BY EXACT PATH then the
    # idempotent install re-runs (rerun-safe by cmake semantics, SR4 L5 precedent).
    local tree=$1 brand=$2 btype=$3 prefix=$4 staging=${5:-}
    local app_tree="$ROOT/build/app-tree"
    local cfg=(cmake --preset default -B "$app_tree" "-DMEDIASERVO_APP_TREE=$tree" "-DMEDIASERVO_BRAND=$brand" "-DMEDIASERVO_APP_STAGING=$staging" "-DCMAKE_BUILD_TYPE=$btype")
    [ "$tree" = server ] && cfg+=("-DMEDIASERVO_SERVER_OUT_DIR=${MSRTC_OUT_ROOT:-$ROOT/out}/server")
    echo "\$ ${cfg[*]}  (cwd: $ROOT)"
    (cd "$ROOT" && "${cfg[@]}") || exit $?
    local attempt=1 blob rc f
    while :; do
        blob=$( (cd "$ROOT" && cmake --install "$app_tree" --prefix "$prefix") 2>&1 ) && return 0
        rc=$?
        if { printf '%s' "$blob" | grep -qi busy || printf '%s' "$blob" | grep -q 'Text file'; } && [ "$attempt" -lt 3 ]; then
            echo "  install hit busy artifacts — killing occupiers, retrying (${attempt}/3)" >&2
            for f in "$prefix"/bin/*; do [ -f "$f" ] && _msvc_kill_using "$f"; done
            attempt=$((attempt + 1))
        else
            echo "Error: cmake --install $tree app tree into $prefix failed (rc=$rc):" >&2
            printf '%s' "$blob" | tail -c 600 >&2
            exit 1
        fi
    done
}
_ms_check() {
    # was python _check — dependency probe with a clear error (never silent)
    command -v "$1" >/dev/null 2>&1 || { echo "Error: missing dependency '$1' — $2" >&2; exit 1; }
}

# =============================================================================
# SR6 batch-beta-2 -- build family, bash-owned (moved out of mediaservo_cli.py;
# echo/command shapes mirror the retired python exactly; the python
# _run/_run_or_exit echo convention `$ cmd  (cwd: X)` is reproduced per leg).
# =============================================================================
_ms_cargo_target_base() {
    # Reuse scripts/_common.sh single cargo target-dir resolver (cargo metadata,
    # CARGO_TARGET_DIR fallback, then workspace target/).
    bash "$ROOT/scripts/_common.sh" 2>/dev/null || printf '%s' "${CARGO_TARGET_DIR:-$ROOT/target}"
}
_ms_build_host() {
    local rel="${1:-0}" cmd=(cargo build)
    [ "$rel" = 1 ] && cmd+=(--release)
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    cmd+=(-p mediaservo-host -p mediaservo-client)
    echo "\$ ${cmd[*]}"
    "${cmd[@]}" || exit $?
    echo "✓ host build complete (pure compile to target/ — assembly and branding happen at deploy: mediaservo deploy host --prefix <X>)"
}
_ms_ensure_admin_dist() {
    # incremental by mtime (C24/C13 dual-track parity): dist missing or any src
    # file newer than dist/index.html → pnpm build:admin; zero cost otherwise.
    local dist="$ROOT/www/apps/admin/dist/index.html" src="$ROOT/www/apps/admin/src"
    # www/packages is scanned too: every app imports @mediaservo/{client,react,talk-ui,ui}
    # from source, so a package change must invalidate the app dist. Checking only
    # apps/<app>/src silently shipped a stale bundle (V59 P1: a talk-ui fix never
    # reached the lab build).
    if [ -f "$dist" ] && [ -d "$src" ] && [ -z "$(find "$src" "$ROOT/www/packages" -type f -newer "$dist" -print -quit 2>/dev/null)" ]; then
        echo "admin dist up to date (www/apps/admin/dist — no src changes) — skipping frontend build, reusing existing dist"
        return 0
    fi
    _ms_check pnpm "pnpm not installed — required for the frontend build (or run manually: cd www && pnpm build:admin)"
    echo "admin dist stale/missing — building frontend (tsc -b && vite build)..."
    echo "\$ pnpm build:admin  (cwd: $ROOT/www)"
    (cd "$ROOT/www" && pnpm build:admin) || exit $?
}
_ms_ensure_voice_dist() {
    # voice app dist (container-build-rework B3.2/P2-C3): the deploy tree
    # stages web/voice and the R8 smoke asserts /voice content — missing dist
    # must FATAL loud (AppTree web-legs parity), never silently hollow.
    local dist="$ROOT/www/apps/voice/dist/index.html" src="$ROOT/www/apps/voice/src"
    # www/packages is scanned too: every app imports @mediaservo/{client,react,talk-ui,ui}
    # from source, so a package change must invalidate the app dist. Checking only
    # apps/<app>/src silently shipped a stale bundle (V59 P1: a talk-ui fix never
    # reached the lab build).
    if [ -f "$dist" ] && [ -d "$src" ] && [ -z "$(find "$src" "$ROOT/www/packages" -type f -newer "$dist" -print -quit 2>/dev/null)" ]; then
        echo "voice dist up to date (www/apps/voice/dist — no src changes) — skipping frontend build, reusing existing dist"
        return 0
    fi
    _ms_check pnpm "pnpm not installed — required for the frontend build (or run manually: cd www && pnpm build:voice)"
    echo "voice dist stale/missing — building frontend (tsc -b && vite build)..."
    echo "[build] pnpm build:voice  (cwd: $ROOT/www)"
    (cd "$ROOT/www" && pnpm build:voice) || exit $?
}
_ms_ensure_monitor_dist() {
    # monitor app dist (admin-prototype-restyle P3④, D10=B): the deploy tree
    # stages web/monitor and caddy /monitor serves it same-origin (shared JWT).
    # Loud-missing parity with admin/voice (AppTree web-legs), never silently hollow.
    local dist="$ROOT/www/apps/monitor/dist/index.html" src="$ROOT/www/apps/monitor/src"
    # www/packages is scanned too: every app imports @mediaservo/{client,react,talk-ui,ui}
    # from source, so a package change must invalidate the app dist. Checking only
    # apps/<app>/src silently shipped a stale bundle (V59 P1: a talk-ui fix never
    # reached the lab build).
    if [ -f "$dist" ] && [ -d "$src" ] && [ -z "$(find "$src" "$ROOT/www/packages" -type f -newer "$dist" -print -quit 2>/dev/null)" ]; then
        echo "monitor dist up to date (www/apps/monitor/dist — no src changes) — skipping frontend build, reusing existing dist"
        return 0
    fi
    _ms_check pnpm "pnpm not installed — required for the frontend build (or run manually: cd www && pnpm build:monitor)"
    echo "monitor dist stale/missing — building frontend (tsc -b && vite build)..."
    echo "[build] pnpm build:monitor  (cwd: $ROOT/www)"
    (cd "$ROOT/www" && pnpm build:monitor) || exit $?
}
_ms_build_web() {
    # frontend-only fast lane: vite invocation stays here (language-native builder,
    # F30); the placement rides the app-tree cmake face (staging=web).
    _ms_ensure_admin_dist
    _ms_ensure_voice_dist
    _ms_ensure_monitor_dist
    _msvc_app_install server "" Debug "${MSRTC_OUT_ROOT:-$ROOT/out}/server" web
}
_ms_build_stage_weaknet() {
    # $1=release flag — ordering contract [bF4 bF5 BA-15]: compiles BEFORE the
    # server build (mediasoup-hung trees never guilt-by-associate it); its own
    # failure only WARNs (degraded polarity carried from the retired python).
    local cmd=(cargo build) rc=0
    [ "$1" = 1 ] && cmd+=(--release)
    cmd+=(-p mediaservo-weaknet)
    if ! command -v cargo >/dev/null 2>&1; then
        echo "WARN: weaknet staging skipped (cargo unavailable: command not found) — not blocking the server build" >&2
        return 0
    fi
    echo "\$ ${cmd[*]}"
    "${cmd[@]}" || rc=$?
    if [ "$rc" != 0 ]; then
        echo "WARN: weaknet compile failed (rc=$rc) — not blocking the server build; the app-tree weaknet row WARNs if nothing stageable is found (re-run build server after troubleshooting)" >&2
    fi
    return 0
}

# B4 (container-build-rework R1): `build image <prod|dev>` verb family.
# prod = docker/server/Dockerfile (tree-packaged prod image, ${brand}-server:<ver>);
# dev = docker/builder/Dockerfile (native toolchain image, ${brand}-builder:v1).
# Supersedes `build server --image runtime|dev` (deprecation window below).
_ms_image_summary() {  # R21⑤ build-completion summary: name:tag + size + duration
    local image="$1" t0="$2" size dur
    size=$(docker image inspect "$image" --format '{{.Size}}' 2>/dev/null || echo 0)
    dur=$(( $(date +%s) - t0 ))
    echo "✓ built image $image ($(( size / 1024 / 1024 )) MiB, ${dur}s)"
}
_ms_build_image() {
    local face="${1:-}"; [ $# -gt 0 ] && shift
    local tag="" mirror="cn"
    while [ $# -gt 0 ]; do
        case "$1" in
            --tag) tag="${2:?build image --tag needs a value}"; shift 2 ;;
            --mirror) mirror="${2:?build image --mirror needs a value}"
                      case "$mirror" in cn|upstream) ;; *) echo "ERROR: build image --mirror: invalid choice '$mirror' (cn|upstream)" >&2; return 2 ;; esac
                      shift 2 ;;
            -h|--help)
                cat <<'BIEOF'
usage: mediaservo build image <prod|dev> [--tag TAG] [--mirror cn|upstream]

Container image build (container-build-rework R1; supersedes build server
--image). Materials ride the git tree; the parent 3rdparty wrap/oxmgr layers
auto-wire as build contexts when present.
  prod   docker/server/Dockerfile -> ${brand}-server:<ver> (+latest); tree-packaged
         production image (server + caddy + oxmgr PID1, bookworm-slim).
         --tag TAG   image tag (default: workspace version — C43/D303 single source)
  dev    docker/builder/Dockerfile -> ${brand}-builder:v1; native toolchain image
         for the ssh-resident dev container (mediaservo dev up). FIXED tag —
         three-point contract (docker/server/Dockerfile FROM / dev up / here); manual
         bump v1->v2 on semantic toolchain changes, --tag is prod-only.
  <brand> resolution: env MEDIASERVO_BRAND (the parent shell injects it —
         the parent shell build image ... is the branded entry) > derived from
         out/server/bin (first *-server) > upstream mediaservo (standalone).
  --mirror cn|upstream   apt/cargo/pip mirror posture (default cn; upstream=CI)
Examples:
  mediaservo build image prod                 # mediaservo-server:<tag>
  mediaservo build image prod --tag <ver>     # explicit tag
  mediaservo build image dev && mediaservo dev up
BIEOF
                return 0 ;;
            *) echo "ERROR: build image: unexpected argument $1" >&2; return 2 ;;
        esac
    done
    case "$face" in prod|dev) ;; *) echo "ERROR: build image: face must be prod|dev (got '${face:-}')" >&2; return 2 ;; esac
    _ms_check docker "install docker and start the daemon"
    local brand t0 image
    brand="$(_ms_image_brand)"   # env (parent injects) > out-tree derivation > mediaservo
    _ms_require_tag "$brand" "brand" || return 2
    t0=$(date +%s)
    if [ "$face" = prod ]; then
        [ -n "$tag" ] || tag=$(_ms_workspace_version)
        _ms_require_tag "$tag" "build image prod" || return 1
        image="${brand}-server:${tag}"
        # D303/B4: "sha" or "sha-dirty" (one rule, see _ms_rev — untracked files count
        # because the docker context is $ROOT; gitignored ones do not). The release
        # gate, not this build, is what refuses -dirty.
        local git_rev; git_rev="$(_ms_rev "$ROOT")"
        local bctx=() wrap="$ROOT/../../3rdparty/mediasoup-worker" ox="$ROOT/../../3rdparty/oxmgr"
        [ -d "$wrap" ] && bctx+=(--build-context "wrapcache=$(cd "$wrap" && pwd -P)") \
            || echo "WARN: pinned wrap layer $wrap absent — the worker's meson wraps resolve online (CI posture; mainland stalls likely)" >&2
        if [ ! -d "$ox" ]; then
            echo "ERROR: build image prod needs the pinned parent layer $ox (the oxmgrpkg COPY hard-fails without it) — the tree-packaged image is a PARENT-workspace deliverable (R2: materials ride the parent git tree); run it from the parent shell (build image prod). Standalone MediaServo builds native trees (build/deploy server), not the container image." >&2
            return 1
        fi
        bctx+=(--build-context "oxmgrpkg=$(cd "$ox" && pwd -P)")
        echo "\$ docker build -f docker/server/Dockerfile -t $image --build-arg MEDIASERVO_VERSION=$tag --build-arg GIT_REV=$git_rev --build-arg MIRROR=$mirror --build-arg BRAND=$brand --build-arg BUILDER_IMAGE=${brand}-builder:v1 ${bctx[*]:-} ."
        docker build -f docker/server/Dockerfile -t "$image" \
            --build-arg "MEDIASERVO_VERSION=$tag" \
            --build-arg "GIT_REV=$git_rev" \
            --build-arg "MIRROR=$mirror" \
            --build-arg "BRAND=$brand" \
            --build-arg "BUILDER_IMAGE=${brand}-builder:v1" \
            "${bctx[@]}" "$ROOT" || return $?
        docker tag "$image" "${brand}-server:latest"
    else
        # Toolchain-generation tag: v1 is a THREE-POINT CONTRACT — docker/server/Dockerfile
        # stage1 `FROM mediaservo-builder:v1`, this build, and the `dev up` default.
        # Bump v1->v2 ONLY on semantic toolchain changes (compiler / cmake pin /
        # node / mirror posture), never per product release (the product axis is
        # the prod image tag). Manual bump, all points together (oxmgr-archive
        # precedent: the literal IS the version source). Hence --tag is prod-only.
        if [ -n "$tag" ]; then
            echo "ERROR: build image --tag is prod-only — the builder tag (v1) is a three-point contract (docker/server/Dockerfile FROM / dev up / here); bump it manually per the PLAN governance instead" >&2
            return 2
        fi
        image="${brand}-builder:v1"
        # The caddy layer downloads from github releases (foreign) — pass the
        # proxy build-args through (mainland reachability; same posture as the
        # retired build server --image runtime path). NO_PROXY stays proxy-free.
        echo "\$ docker build -f docker/builder/Dockerfile -t $image --build-arg MIRROR=$mirror ."
        docker build -f docker/builder/Dockerfile -t "$image" --build-arg "MIRROR=$mirror" \
            --build-arg "BUILDER_TAG=v1" \
            --build-arg "BUILDER_NAME=${brand}-builder" \
            --build-arg "GIT_REV=$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo unknown)" \
            --build-arg "HTTP_PROXY=${HTTP_PROXY:-${http_proxy:-}}" \
            --build-arg "HTTPS_PROXY=${HTTPS_PROXY:-${https_proxy:-}}" \
            --build-arg "NO_PROXY=${NO_PROXY:-${no_proxy:-}}" "$ROOT" || return $?
    fi
    _ms_image_summary "$image" "$t0"
}

_ms_build_server() {
    # $1=image (''|runtime|dev) $2=native(0/1) $3=release(0/1)
    # default native (user ruling B); Docker only on explicit --image.
    # weaknet staging serves the native app tree only — the image never
    # contains it; skip on --image paths (B1/container-build-rework).
    if [ -z "$1" ] || [ "$2" = 1 ]; then
        _ms_build_stage_weaknet "$3"
    fi
    local out_server="${MSRTC_OUT_ROOT:-$ROOT/out}/server" sbt=Debug
    [ "$3" = 1 ] && sbt=Release
    if [ "$2" = 1 ] || [ -z "$1" ]; then
        _ms_ensure_admin_dist
        _ms_ensure_voice_dist
        _ms_ensure_monitor_dist
        _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
        if [ -z "${MESON:-}" ] && [ "${MEDIASERVO_NO_PIXI:-}" != 1 ]; then
            echo "Error: MESON environment variable not set — invoke via ./mediaservo.sh (source pixi-shell.sh injects the activation env)" >&2
            exit 2
        fi
        # Plan-Y mediasoup wrap layer: the parent pins 3rdparty/mediasoup-worker/
        # (per-file .sha256; hashes = the crate's .wrap pins). meson resolves
        # sources+patches from it by filename -> zero network. Structural
        # discovery, same posture as the cmake faces (MediaServoMesonCache.cmake);
        # standalone checkout (no sibling layer) keeps the download behavior.
        # MEDIASOUP_LOCAL_DEV=1 is the anti-purge pairing: without it the
        # post-build `invoke clean-all` runs `meson subprojects purge
        # --include-cache` and DELETES the pinned archives (measured).
        if [ -z "${MESON_PACKAGE_CACHE_DIR:-}" ] && [ -d "$ROOT/../../3rdparty/mediasoup-worker" ]; then
            MESON_PACKAGE_CACHE_DIR="$(cd "$ROOT/../../3rdparty/mediasoup-worker" && pwd -P)"
            export MESON_PACKAGE_CACHE_DIR
            export MEDIASOUP_LOCAL_DEV=1
        fi
        local cargs=(cargo build)
        [ "$3" = 1 ] && cargs+=(--release)
        cargs+=(-p mediaservo-server)
        echo "\$ ${cargs[*]}"
        # MESON/MESON_ARGS pop (tasks.py env pitfall, T1 unset semantics — the
        # assertion above only proxies "activated via mediaservo.sh")
        env -u MESON -u MESON_ARGS "${cargs[@]}" || exit $?
        local brand="${MEDIASERVO_BRAND:-}"
        [ -n "$brand" ] || brand=$(_ms_derive_brand_server "$out_server/bin")
        # PIT-191 single-point branding: env -> in-tree derivation -> upstream,
        # rides -DMEDIASERVO_BRAND (swap-install rows, staging=build).
        _msvc_app_install server "$brand" "$sbt" "$out_server" build
        echo "server assembly staged: out/server/ (bin/etc/web — app-tree rules, brand ${brand:-mediaservo})"
        # B3: the caddy vendor copy and the etc seed (server.yaml template +
        # accounts/devices) are app-tree placement now (MediaServoAppTree.cmake
        # build-face legs, first-writer-wins) — the CLI seeding tail is gone.
        return 0
    fi
    # Unreachable post-B4: the build-case deprecation intercept maps
    # `build server --image runtime|dev` to `build image prod|dev` and exits
    # before this call; the legacy embedded-line targets (Dockerfile runtime
    # stage / docker-compose.dev.yml build) retired with those files.
    echo "ERROR: _ms_build_server: --image path retired — use 'mediaservo build image prod|dev'" >&2
    exit 2
}
_ms_build_client() {
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    echo "\$ cargo build -p mediaservo-client"
    cargo build -p mediaservo-client || exit $?
}

# =============================================================================
# SR6 batch-beta-2 -- C++ example surface (p3 W0/G7; was _cmd_build_example /
# _cmd_run_example / _cmd_test_example). Directory contract (plan
# directory-artifacts-convergence batch ①, rulings C-D8/C-D9): the user-facing
# name is the directory under examples/<band>/ (default band cxx; a band prefix
# cxx|c|py|rs is accepted and validated); target/artifact carry the brand —
# dir + prefix == target == artifact (G4 upgraded, mediaservo-example-<dir>).
# F25 bridge: the cmake children get the SYSTEM constitution (conda build vars
# dropped, .pixi/envs bins scrubbed from PATH) — the one legit strip site;
# the band root's own probe reads the same signals (keep the lists aligned).
# =============================================================================
_MS_EXAMPLES_BUILD="$ROOT/target/examples/build"
_MS_EXAMPLES_BIN="$ROOT/target/examples/bin"
_ms_example_split() {  # $1 = [band/]name → prints "band<TAB>name", defaults cxx
    local spec=$1 band=cxx name=$1
    if [[ "$spec" == */* ]]; then band=${spec%%/*}; name=${spec#*/}; fi
    case "$band" in
        cxx|py|rs) ;;
        c) echo "[example] band 'c' is gcc material (examples/c/, compiled by scripts/e2e-bindings.sh; no CLI build/run)" >&2; return 2 ;;
        *) echo "[example] unknown band '$band' (cxx|c|py|rs)" >&2; return 2 ;;
    esac
    printf '%s\t%s' "$band" "$name"
}
_MS_STRIP_ENV=(env -u CC -u CXX -u CFLAGS -u CXXFLAGS -u CPPFLAGS -u LDFLAGS -u CPATH -u C_INCLUDE_PATH -u CPLUS_INCLUDE_PATH -u CONDA_PREFIX -u CMAKE_PREFIX_PATH -u PKG_CONFIG_PATH -u PKG_CONFIG_SYSROOT_DIR -u COMPILER_PATH -u LIBRARY_PATH)
_ms_scrubbed_path() {
    printf '%s' "$PATH" | tr ':' '\n' | grep -v '/\.pixi/envs/' | paste -sd: -
}
_ms_bridge_env() {  # prints the PATH=... assignment arg for the _MS_STRIP_ENV prefix
    # The strip's job is to drop conda/pixi contamination (_MS_STRIP_ENV vars +
    # the .pixi/envs PATH entries) -- it is NOT the place to decide which system
    # tool wins. The old `PATH=/usr/bin:$sp` forced the distro package ahead of
    # the FHS system tier, so a host with a newer /usr/local/bin/cmake (3.31)
    # still resolved the distro one (/usr/bin, 3.16 on Ubuntu 20.04) and every
    # `cmake_minimum_required(3.24+)` face died. Keep the order the host already
    # declares: /usr/local before /usr/bin, exactly as FHS intends.
    # (2026-12-02: build bindings pulled in the example face and died on 3.16.3)
    local sp; sp=$(_ms_scrubbed_path)
    if [ -n "$sp" ]; then echo "PATH=$sp"; else echo "PATH=/usr/local/bin:/usr/bin:/bin"; fi
}
_ms_examples_is_lib() {  # $1=name → prints 0/1; rc1 when the example is unknown (cxx band)
    # SDK tools live at examples/sdk/cxx/<name> (outside the G4 glob), target = shipped bin name.
    case "$1" in
        framebus_viewer|framebus_stats|framebus_top)
            [ -f "$ROOT/examples/sdk/cxx/$1/CMakeLists.txt" ] || return 1
            echo 0; return 0 ;;
    esac
    local cml="$ROOT/examples/cxx/$1/CMakeLists.txt"
    [ -f "$cml" ] || return 1
    if grep -q "add_library(" "$cml"; then echo 1; else echo 0; fi
}

# =============================================================================
# SR6 batch-beta-2 -- bindings face (was _cmd_build_bindings). The DELIVERY
# layout legs are cmake install rules (SR4 L1-L4 + SR6 batch-5 rows in
# cmake/MediaServoBindings.cmake — one leg one owner); what stays here is the
# cargo invocation pair, the DEV-tree .so.<MAJOR> shim links (ruled-away
# territory: target/ dev tree is not a delivery concern — SR4 P3 audit T0 #2),
# and the pip wheel mechanics (language-native packaging per SR4 §1.3 / N6).
# =============================================================================
_ms_workspace_version() {
    # [workspace.package] version — the C43 single source (no tomllib needed)
    sed -n '/\[workspace.package\]/,/^\[/p' "$ROOT/Cargo.toml" | sed -n 's/^version *= *"\([^"]*\)".*/\1/p' | head -1
}
_ms_require_tag() {  # <value> <what>: empty or image-name-hostile names fail loudly, not at docker
    ms_require_tag "$@"
}
_ms_ensure_dev_cdylibs() {  # $1=out_dir $2=major
    # CMake configure can leave the dev-tree unversioned cargo outputs absent
    # while the deps/ real artifact remains. Restore exactly what the generated
    # install rows expect: target/{debug,release}/libmediaservo_<sdk>.so and the
    # dev-tree SONAME shim. Delivery layout itself is still cmake-owned.
    local out_dir=$1 major=$2 sdk base dep shim
    for sdk in field link deck client node; do
        base="$out_dir/libmediaservo_${sdk}.so"
        if [ "$sdk" = node ]; then
            shim=""
        else
            shim="$out_dir/libmediaservo_${sdk}.so.$major"
        fi
        if [ ! -e "$base" ]; then
            dep="$out_dir/deps/libmediaservo_${sdk}.so"
            if [ ! -e "$dep" ]; then
                dep="$(find "$out_dir/deps" -maxdepth 1 -name "libmediaservo_${sdk}-*.so" -type f -print -quit 2>/dev/null || true)"
            fi
            if [ -n "$dep" ] && [ -e "$dep" ]; then
                cp -p "$dep" "$base"
            fi
        fi
        if [ -n "$shim" ] && [ -e "$base" ] && [ ! -e "$shim" ]; then
            ln -s "libmediaservo_${sdk}.so" "$shim"
        fi
    done
}

_ms_ensure_tools() {  # $1=required(1/0) $2=release(0/1); T0/T1 have no GUI runtime deps (G4)
    local required=${1:-0} release=${2:-0} missing=0 t bin src
    for t in stats top; do
        bin="$ROOT/target/examples/bin/mediaservo-framebus-$t"
        src="$ROOT/examples/sdk/cxx/framebus_$t"
        if [ ! -x "$bin" ] ||
            { [ -d "$src" ] && [ -n "$(find "$src" -newer "$bin" -type f 2>/dev/null | head -1)" ]; }; then
            missing=1
        fi
    done
    if [ "$missing" = 1 ]; then
        echo "[tools] building framebus_stats/framebus_top (G4 auto-build)" >&2
        ( _ms_build_example "$release" framebus_stats framebus_top ) >&2 || true
    fi
    for t in stats top; do
        [ -x "$ROOT/target/examples/bin/mediaservo-framebus-$t" ] && continue
        if [ "$required" = 1 ]; then
            echo "Error: mediaservo-framebus-$t missing at $ROOT/target/examples/bin after auto-build (G4)" >&2
            return 1
        fi
        echo "[tools] WARNING: mediaservo-framebus-$t not built (run build example framebus_$t)" >&2
    done
    return 0
}

_ms_ensure_viewer() {  # $1=release(0/1); J4: the viewer is optional — never fatal here
    local release=${1:-0}
    local bin="$ROOT/target/examples/bin/mediaservo-framebus-viewer"
    # G4: the console/TUI tools ship with the host and SDK too, and never depend on X11.
    _ms_ensure_tools 1 "$release" || return 1
    # Present AND not stale: a package/deploy must not ship a binary older than its source.
    if [ -x "$bin" ] &&
        [ -z "$(find "$ROOT/examples/sdk/cxx/framebus_viewer" -newer "$bin" -type f 2>/dev/null | head -1)" ]; then
        return 0
    fi
    # J3/J4: no supply -> no viewer, and no failure. The consumer (deploy/package)
    # continues; the CMake install rows only stage what exists.
    _ms_gui_resolve_supply "${_MS_GUI_SUPPLY_CLI:-}"
    if [ "$_MS_GUI_SUPPLY" = none ]; then
        echo "[viewer] WARNING: viewer skipped — $_MS_GUI_SUPPLY_REASON" >&2
        return 0
    fi
    # Build only where a toolchain/gui-deps face can exist; clean CI (no pixi, no SDL
    # prefix) must stay green for bindings-only jobs.
    local sdl_prefix
    sdl_prefix=$(ls -d "$ROOT"/build/3rdparty/sdl3*/sdl3/install-*/lib/cmake/SDL3 2>/dev/null | head -1)
    if [ -z "$sdl_prefix" ] && ! command -v pixi >/dev/null 2>&1; then
        echo "[viewer] WARNING: viewer skipped — no gui-deps toolchain (pixi/SDL prefix missing)" >&2
        return 0
    fi
    echo "[viewer] building framebus_viewer (D2 auto-build)" >&2
    ( _ms_build_example "$release" framebus_viewer ) >&2 || true
    [ -x "$bin" ] && return 0
    echo "[viewer] WARNING: viewer not produced — this tree omits it (run build example framebus_viewer)" >&2
    return 0
}

_ms_sdk_finalize() {  # $1=sdk_root — merge manifest.d/*.json -> MANIFEST.json + SHA256SUMS (S4)
    local root="$1" ver plat arch head complete=true leg f c d
    ver="$(_ms_workspace_version)"; plat="$(uname -s | tr '[:upper:]' '[:lower:]')"; arch="$(uname -m)"
    head="$(_ms_git_out rev-parse HEAD 2>/dev/null || echo unknown)"
    # Required = the legs that link the native core (native/python/node). web is a
    # pure JS/TS client package (www/packages/*) consumed over WS/REST, not a native
    # binding: it is a separate delivery unit and does not gate native-SDK
    # completeness (D310 2026-12-07 ruling A; PIT-279).
    local required="native python node" present=""
    for leg in $required; do [ -f "$root/manifest.d/$leg.json" ] && present="$present $leg" || complete=false; done
    for f in "$root"/manifest.d/*.json; do
        [ -e "$f" ] || continue
        c=$(python3 -c "import json;print(json.load(open('$f'))['source_commit'])" 2>/dev/null)
        d=$(python3 -c "import json;print(json.load(open('$f'))['source_dirty'])" 2>/dev/null)
        [ "$c" = "$head" ] || complete=false
        [ "$d" = "True" ] && complete=false
    done
    printf '{"version":"%s","platform":"%s","arch":"%s","complete":%s,"source_commit":"%s","legs":"%s","generated_at":"%s"}\n' \
        "$ver" "$plat" "$arch" "$complete" "$head" "$(echo $present | tr ' ' ',')" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$root/MANIFEST.json"
    ( cd "$root" && find . -type f ! -name SHA256SUMS -exec sha256sum {} + > SHA256SUMS )
    echo "finalized: $root/MANIFEST.json complete=$complete (legs:$present)"
}
_ms_sdk_write_manifest_shard() {  # $1=sdk_root $2=leg — S4: per-leg manifest.d shard
    local root="$1" leg="$2" commit dirty=false ver plat arch ts
    commit="$(_ms_git_out rev-parse HEAD 2>/dev/null || echo unknown)"
    [ -n "$(_ms_git_out status --porcelain --untracked-files=no 2>/dev/null)" ] && dirty=true
    ver="$(_ms_workspace_version)"; plat="$(uname -s | tr '[:upper:]' '[:lower:]')"; arch="$(uname -m)"
    ts="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    mkdir -p "$root/manifest.d"
    printf '{"leg":"%s","version":"%s","platform":"%s","arch":"%s","source_commit":"%s","source_dirty":%s,"generated_at":"%s"}\n' \
        "$leg" "$ver" "$plat" "$arch" "$commit" "$dirty" "$ts" > "$root/manifest.d/$leg.json"
}
# (_ms_sdk_refresh_window retired — D310 ruling 6/7: out/bindings is an independent
# real tree filled by `deploy bindings` (cmake install + STALE_GLOB sweep); deploy
# sdk no longer touches it.)
_ms_build_sdk() {  # $1=only $2=clean $3=clean_all $4=release
    local sdk_only="$1" release="${4:-0}"
    . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null || { echo "build sdk: missing scripts/sdk/legs.sh" >&2; exit 1; }
    local ver; ver=$(_ms_workspace_version)
    local sdk_root="${MEDIASERVO_SDK_ROOT:-${MSRTC_OUT_ROOT:-$ROOT/out}/sdk/$ver}"
    # R29: --clean is an orchestration pre-step on the version tree (staging untouched)
    if [ "${2:-0}" = 1 ]; then echo "[build sdk] --clean: rm -rf $sdk_root"; rm -rf "$sdk_root"
    elif [ "${3:-0}" = 1 ]; then local sdk_base="${MEDIASERVO_SDK_ROOT:-${MSRTC_OUT_ROOT:-$ROOT/out}/sdk}"; echo "[build sdk] --clean-all: rm -rf $sdk_base"; rm -rf "$sdk_base"; fi
    if [ -n "$sdk_only" ] && ! sdk_is_build_leg "$sdk_only"; then
        echo "build sdk --only: invalid choice '$sdk_only' (choose from: $SDK_BUILD_LEGS)" >&2; exit 2
    fi
    case "$sdk_only" in
        native|native-all) _ms_build_sdk_native "$release" ;;
        "") echo "[build sdk] no --only: building all available legs (native/python/node; web pending S2)"
            _ms_build_sdk_native "$release" || exit $?
            _ms_build_sdk_python "$release" || exit $?
            _ms_build_sdk_node "$release" || exit $? ;;
        python) _ms_build_sdk_python "$release" ;;
        node) _ms_build_sdk_node "$release" ;;
        web) echo "build sdk --only web: not yet migrated (S2)" >&2; exit 1 ;;
    esac
}
_ms_build_sdk_node() {  # $1=release — napi module staged into staging/sdk/node/mediaservo
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    local release="${1:-0}"
    local cmd=(cargo build); [ "$release" = 1 ] && cmd+=(--release); cmd+=(-p mediaservo-node)
    echo "\$ ${cmd[*]}"; "${cmd[@]}" || exit $?
    local profile=debug; [ "$release" = 1 ] && profile=release
    local art="$(_ms_cargo_target_base)/$profile/libmediaservo_node.so"
    [ -e "$art" ] || { echo "build sdk --only node: artifact missing ($art)" >&2; exit 1; }
    local staging="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk/node"
    rm -rf "$staging"; mkdir -p "$staging/mediaservo/lib"
    cp "$art" "$staging/mediaservo/mediaservo.node"
    cp "$ROOT/bindings/node/package.json" "$staging/mediaservo/package.json"
    cp "$ROOT/bindings/node/lib/index.mjs" "$staging/mediaservo/lib/index.mjs"
    echo "node staged: $staging"
}
_ms_build_sdk_python() {  # $1=release — wheel + pip --prefix into staging/sdk/python (R30: build stages)
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    local release="${1:-0}"
    local staging="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk"
    local cmd=(cargo build); [ "$release" = 1 ] && cmd+=(--release)
    local sdk; for sdk in field link deck client; do cmd+=(-p "mediaservo-${sdk}-c"); done
    echo "\$ ${cmd[*]}"; "${cmd[@]}" || exit $?
    local ver major; ver=$(_ms_workspace_version); major=${ver%%.*}
    local profile=debug; [ "$release" = 1 ] && profile=release
    rm -rf "$staging/python"; mkdir -p "$staging/python"
    _ms_build_pywheel "$(_ms_cargo_target_base)/$profile" "$major" "$staging" "$staging/python" || exit $?
    echo "python staged: $staging/python"
}
_ms_build_sdk_native() {  # $1=release — cargo + cmake install --component native --component common into staging
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    local release="${1:-0}"
    local staging="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk/native"
    rm -rf "$staging"; mkdir -p "$staging"
    local cmd=(cargo build); [ "$release" = 1 ] && cmd+=(--release)
    local sdk; for sdk in field link deck client; do cmd+=(-p "mediaservo-${sdk}-c"); done
    echo "\$ ${cmd[*]}"; "${cmd[@]}" || exit $?
    local btype=Debug; [ "$release" = 1 ] && btype=Release
    (cd "$ROOT" && cmake --preset bindings "-DCMAKE_BUILD_TYPE=$btype" "-DMEDIASERVO_BINDINGS_SRC=") || exit $?
    # pixi cmake 3.31.8: multiple --component does NOT accumulate (last wins), so install per component.
    (cd "$ROOT" && cmake --install build/presets/bindings --prefix "$staging" --component native --strip) || exit $?
    (cd "$ROOT" && cmake --install build/presets/bindings --prefix "$staging" --component common --strip) || exit $?
    echo "native staged: $staging"
}
_ms_deploy_sdk() {  # $1=only $2=release — install from staging into the version tree (R30: copy)
    local sdk_only="$1"
    . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null || { echo "deploy sdk: missing scripts/sdk/legs.sh" >&2; exit 1; }
    if [ -n "$sdk_only" ] && ! sdk_is_build_leg "$sdk_only"; then
        echo "deploy sdk --only: invalid choice '$sdk_only' (choose from: $SDK_BUILD_LEGS)" >&2; exit 2
    fi
    local ver; ver=$(_ms_workspace_version)
    local sdk_root="${MEDIASERVO_SDK_ROOT:-${MSRTC_OUT_ROOT:-$ROOT/out}/sdk/$ver}"
    case "$sdk_only" in
        native|native-all)
            local staging="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk/native"
            [ -d "$staging" ] || { echo "deploy sdk --only native: no staging — run 'build sdk --only native' first" >&2; exit 1; }
            mkdir -p "$sdk_root"; cp -a "$staging/." "$sdk_root/"
            _ms_sdk_write_manifest_shard "$sdk_root" native
            echo "native deployed: $sdk_root" ;;
        python)
            local pystag="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk"
            [ -d "$pystag/python" ] || { echo "deploy sdk --only python: no staging — run 'build sdk --only python' first" >&2; exit 1; }
            rm -rf "$sdk_root/python"; mkdir -p "$sdk_root/python"; cp -a "$pystag/python/." "$sdk_root/python/"
            _ms_sdk_write_manifest_shard "$sdk_root" python
            echo "python deployed: $sdk_root/python" ;;
        node)
            local nstag="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/sdk/node"
            [ -d "$nstag" ] || { echo "deploy sdk --only node: no staging — run 'build sdk --only node' first" >&2; exit 1; }
            rm -rf "$sdk_root/node"; mkdir -p "$sdk_root/node"; cp -a "$nstag/." "$sdk_root/node/"
            _ms_sdk_write_manifest_shard "$sdk_root" node
            echo "node deployed: $sdk_root/node" ;;
        "") for leg in native python node; do _ms_deploy_sdk "$leg" "$2" || exit $?; done; _ms_sdk_finalize "$sdk_root" ;;
        web) echo "deploy sdk --only web: not yet migrated (S2)" >&2; exit 1 ;;
        *) echo "deploy sdk: invalid --only '$sdk_only'" >&2; exit 2 ;;
    esac
}
_ms_build_bindings() {  # $1=release(0/1)
    _ms_check cargo "pixi environment not activated? Run first: source bootstrap.sh / pixi.bat"
    _ms_ensure_viewer "$1"   # J4: best-effort — the tools ship even without a viewer
    local staging="${MSRTC_BUILD_ROOT:-$ROOT/build}/staging/bindings" sdk
    mkdir -p "$staging"
    local cmd=(cargo build)
    [ "$1" = 1 ] && cmd+=(--release)
    # Staging discipline (2026-09-29): node/python build artifacts land under
    # target/ (gitignored) — zero writes into the source bindings/ trees.
    for sdk in field link deck client; do cmd+=("-p" "mediaservo-${sdk}-c"); done
    echo "\$ ${cmd[*]}"
    "${cmd[@]}" || exit $?
    local major ver; ver=$(_ms_workspace_version); major=${ver%%.*}  # shim crates are workspace-inherited (S3)
    local profile=debug; [ "$1" = 1 ] && profile=release
    local out_dir="$(_ms_cargo_target_base)/$profile"
    for sdk in field link deck client; do
        # dev .so.<MAJOR> shim (D241 DT_NEEDED resolution) — ruled-away: the
        # target/ DEV tree, never the delivery layout
        rm -f "$out_dir/libmediaservo_${sdk}.so.$major"
        ln -s "libmediaservo_${sdk}.so" "$out_dir/libmediaservo_${sdk}.so.$major"
    done
    # node bindings (napi-rs .node; FFmpeg dynamic-lib linking done via build.rs)
    local ncmd=(cargo build)
    [ "$1" = 1 ] && ncmd+=(--release)
    ncmd+=(-p mediaservo-node)
    echo "\$ ${ncmd[*]}"
    "${ncmd[@]}" || exit $?
    local bind_dst="${MSRTC_OUT_ROOT:-$ROOT/out}/bindings"
    # lib triple (D241) + N7 strip + headers + .pc/cmake transport + stale
    # sweeps + node/docs/python placement = cmake install rows (SR4 L1-L4,
    # batch-5). --strip is mandatory here: the STRIP CODE legs gate on
    # CMAKE_INSTALL_DO_STRIP — install(FILES) rows are NOT covered by --strip
    # itself, that is precisely why the legs exist. SRC reset is EXPLICIT:
    # deploy may have left MEDIASERVO_BINDINGS_SRC in the cache; the build
    # assembly configures ROWS mode, never inherits mirror mode.
    local _btype=Debug; [ "$1" = 1 ] && _btype=Release
    echo "\$ cmake --preset bindings -DCMAKE_BUILD_TYPE=$_btype -DMEDIASERVO_BINDINGS_SRC=  (cwd: $ROOT)"
    (cd "$ROOT" && cmake --preset bindings "-DCMAKE_BUILD_TYPE=$_btype" "-DMEDIASERVO_BINDINGS_SRC=") || exit $?
    _ms_ensure_dev_cdylibs "$out_dir" "$major"
    echo "\$ cmake --install build/presets/bindings --prefix $bind_dst --strip  (cwd: $ROOT)"
    # PIT-286 (corrected 2026-12-08): `install(DIRECTORY)` decides skip-vs-copy by **mtime**
    # (dest newer than src => "Up-to-date"); the install manifest is WRITE-ONLY (cmake_install.cmake
    # only `file(WRITE)`s it, nothing reads it to plan the install). A frozen <prefix>/include comes
    # from dest files newer than the sources (a `cp -a`/rsync mirror, or a restored tree), so the
    # real cure is refreshing mtimes / recopying. We still drop the write-only manifest (single
    # file, never the build dir) when it points elsewhere so the next run re-plans cleanly.
    local _man="$ROOT/build/presets/bindings/install_manifest.txt"
    if [ -f "$_man" ] && ! grep -qF "$bind_dst/include" "$_man"; then
        echo "  note: install manifest points elsewhere ($_man) - refreshing (headers re-plan)" >&2
        rm -f "$_man"
    fi
    (cd "$ROOT" && cmake --install build/presets/bindings --prefix "$bind_dst" --strip) || exit $?
    _ms_build_pywheel "$out_dir" "$major" "$staging" "$bind_dst" || exit $?
    local n_docs n_lib
    n_docs=$(ls "$bind_dst"/docs/sdk-cxx/*.md 2>/dev/null | wc -l)
    n_lib=$(find "$bind_dst/lib" -maxdepth 1 -name 'libmediaservo_*' 2>/dev/null | wc -l || true)
    echo "bindings build complete: libmediaservo_{field,link,deck,client}.so version-full triple + node + python + .pc + cmake ($([ "$1" = 1 ] && echo release || echo debug))"
    echo "bindings delivery layout staged: out/bindings/ (lib $n_lib files + include/mediaservo + pkgconfig + cmake + python + wheel + node + docs/sdk-cxx $n_docs volumes)"
}
_ms_build_pywheel() {  # $1=out_dir $2=major $3=staging $4=bind_dst — fat wheel
    # (_libs real files, DT_NEEDED self-resolution) + pip --prefix assembly.
    # Ruled-away (SR4 P3 audit): wheel CONTENTS are language-native packaging
    # territory; the _libs copies feed the WHEEL, never the cmake-laid tree.
    local out_dir=$1 major=$2 staging=$3 bind_dst=$4
    local py_src="$staging/python-pkg" rc=0 werr ierr sdk
    rm -rf "$py_src"
    cp -R "$ROOT/bindings/python/mediaservo" "$py_src"
    # ignore= build, __pycache__, _libs, *.egg-info, dist, examples (staging
    # mirror of the pip build root — zero writes into the source tree; py examples
    # live repo-side at examples/py/ since batch ③, the rm stays defensive)
    rm -rf "$py_src/build" "$py_src/__pycache__" "$py_src/_libs" "$py_src/dist" "$py_src/examples" "$py_src"/*.egg-info
    local libs_src="$py_src/mediaservo/_libs"
    mkdir -p "$libs_src"
    local wheel_dir="$bind_dst/wheel"  # pip -w creates it; stale-whl sweep rides the cmake bindings-face legs
    for sdk in field link deck; do  # py domain = the three device-half items (client is the sdk-client package — V1b redundancy guard)
        cp -p "$out_dir/libmediaservo_${sdk}.so" "$libs_src/libmediaservo_${sdk}.so.$major"
        # N7: wheel-embedded _libs are immutable once baked — strip must be front-loaded
        if command -v strip >/dev/null 2>&1; then
            strip --strip-unneeded "$libs_src/libmediaservo_${sdk}.so.$major" 2>/dev/null || echo "  warning: strip libmediaservo_${sdk}.so.$major failed (skipped — delivery size not optimized)"
        fi
        rm -f "$libs_src/libmediaservo_${sdk}.so"
        ln -s "libmediaservo_${sdk}.so.$major" "$libs_src/libmediaservo_${sdk}.so"
    done
    # setuptools build/ cache same-family sweep (09-17 V1b; build/ lives in staging)
    rm -rf "$py_src/build"
    werr=$( (cd "$py_src" && python3 -m pip wheel --no-deps --no-build-isolation -w "$wheel_dir" .) 2>&1 >/dev/null ) || rc=1
    if [ "$rc" != 0 ]; then
        rm -rf "$libs_src"
        echo "Error: wheel build failed — ${werr: -500}" >&2
        exit 1
    fi
    # Force the platform tag (the wheel contains Linux .so — refuse any-tag
    # misinstall across platforms): rewrite the Tag inside WHEEL + rename.
    # H3 interpreter-inline exception (the single surviving python in the build
    # driver): no installed tool face restamps wheel tags (uv/wheel-cli absent —
    # measured 2026-10-23); zipfile logic kept byte-faithful to the retired leg,
    # RECORD untouched by the same design (version stays = pyproject-embedded).
    local tag name wheel fixed
    tag="$(uname -s | tr '[:upper:]' '[:lower:]')_$(uname -m | tr '-' '_')"
    wheel=$(ls -1 "$wheel_dir"/mediaservo-*-py3-none-any.whl 2>/dev/null | head -1)
    if [ -z "$wheel" ]; then
        rm -rf "$libs_src"
        echo "Error: wheel build produced no py3-none-any wheel in $wheel_dir" >&2
        exit 1
    fi
    name=$(basename "$wheel")
    fixed="$wheel_dir/${name/py3-none-any/py3-none-$tag}"
    python3 - "$wheel" "$fixed" "$tag" <<'PYRESTAMP' || rc=1
import os, sys, zipfile
src, dst, tag = sys.argv[1], sys.argv[2], sys.argv[3]
with zipfile.ZipFile(src, "r") as z:
    items = z.infolist()
    data = {i.filename: z.read(i) for i in items}
with zipfile.ZipFile(dst, "w") as z:
    for i in items:
        content = data[i.filename]
        if i.filename.endswith(".dist-info/WHEEL"):
            content = content.replace(b"Tag: py3-none-any", f"Tag: py3-none-{tag}".encode())
        z.writestr(i, content)
os.unlink(src)
PYRESTAMP
    if [ "$rc" != 0 ]; then
        rm -rf "$libs_src"
        exit 1
    fi
    # pip --prefix leaves old data_files (V1b corpse family) — the pre-install
    # sweep of site-packages mediaservo/ + dist-info runs as a cmake bindings-face
    # leg in the --install pass that precedes this invocation (SR6 batch-5).
    ierr=$( (cd "$ROOT" && python3 -m pip install --prefix "$bind_dst" --no-deps "$fixed") 2>&1 >/dev/null ) || rc=1
    rm -rf "$libs_src"  # clean up temp _libs (gitignore as backstop) — finally-parity
    if [ "$rc" != 0 ]; then
        echo "Error: pip install failed — ${ierr: -500}" >&2
        exit 1
    fi
}

# =============================================================================
# SR6 batch-beta-2 -- package driver (was _cmd_package + _cpack_* + C43(8)
# guard + _git_out + _crate_version/_TARGET_CRATE + _resolve_oxmgr/_derive_
# brand_server python twins). The release tree is described by cmake install
# rules (cmake/MediaServoPack.cmake + pack-legs/*.cmake.in) and packed by
# native CPack TGZ; the driver owns invoke + brand + lifecycle only (F29/F30).
# =============================================================================
_ms_target_crate() {  # F12: delivery target -> version-source crate
    case "$1" in
        host) echo mediaservo-host ;;
        server) echo mediaservo-server ;;
        bindings|sdk-field) echo mediaservo-field ;;
        sdk-client) echo mediaservo-client ;;
    esac
}
_ms_crate_version() {  # $1=crate dir name; [package] version, else the workspace one (D303: the four delivery crates all take the else path now)
    local f="$ROOT/crates/$1/Cargo.toml" v
    v=$(sed -n '/^\[package\]/,/^\[/{s/^version *= *"\([^"]*\)".*/\1/p;}' "$f" 2>/dev/null | head -1)
    if [ -n "$v" ]; then echo "$v"; else _ms_workspace_version; fi
}
_ms_git_out() {  # read-only git query: any failure (no git/shallow/timeout) -> rc1,
    # never raises — the degraded surface of the release-integrity guard.
    (cd "$ROOT" && timeout 10 git "$@" 2>/dev/null)
}
_ms_rev() {  # <dir> [path]: "<sha>" or "<sha>-dirty"; "unknown" when git is unavailable
    local rev dirty
    rev="$(_ms_t git -C "$1" rev-parse HEAD 2>/dev/null || echo unknown)"
    if [ -n "${2:-}" ]; then
        dirty="$(_ms_t git -C "$1" status --porcelain -- "$2" 2>/dev/null)" || dirty=__unknown__
    else
        dirty="$(_ms_t git -C "$1" status --porcelain 2>/dev/null)" || dirty=__unknown__
    fi
    if [ "$rev" != unknown ] && [ "$dirty" = __unknown__ ]; then printf 'unknown'; return 0; fi
    [ -z "$dirty" ] || rev="$rev-dirty"
    printf '%s' "$rev"
}
_ms_t() {  # timeout(1) is GNU; macOS has it only via coreutils — degrade, never fail
    if command -v timeout >/dev/null 2>&1; then timeout 10 "$@"; else "$@"; fi
}
_ms_cpack_stage_sdk() {  # $1=staging $2=target $3=brand — L1/L2 halves
    local src="${MSRTC_OUT_ROOT:-$ROOT/out}/bindings" pkg bdir
    if [ ! -e "$src" ]; then echo "Error: out/bindings does not exist — run build bindings first" >&2; exit 1; fi
    # Drift guard (D310 6/7): out/bindings is now an independent real tree, no longer
    # refreshed by `deploy sdk` — a stale tree silently ships the wrong version.
    local _bver _bcore; _bver="$(_ms_workspace_version)"; _bcore="$(ms_semver_core "$_bver")" \
        || { echo "ERROR: invalid workspace version '$_bver' in Cargo.toml" >&2; exit 1; }
    ls "$src"/lib/libmediaservo_*.so."$_bcore" >/dev/null 2>&1 \
        || echo "WARN: out/bindings has no libmediaservo_*.so.$_bcore — stale bindings tree; run 'deploy bindings' (deploy sdk no longer refreshes it)" >&2
    # shellcheck disable=SC2100  # false positive: hyphenated literal assignment inside case body, not arithmetic
    case "$2" in bindings|sdk-field) pkg=sdk-field ;; *) pkg="$2" ;; esac
    bdir="$ROOT/build/packages/$2"   # alias keeps its own cache dir
    local cfg=(cmake --preset default -B "$bdir" "-DMEDIASERVO_PKG=$pkg" "-DMEDIASERVO_PKG_BRAND=$3" "-DMEDIASERVO_BIND_OUT=$src" "-DMEDIASERVO_GUI_DEPS_PROVIDER=${_MS_GUI_PROVIDER:-none}")
    [ "$2" = bindings ] && cfg+=("-DMEDIASERVO_PKG_ALIAS=sdk")   # one-cycle naming slot (F12)
    echo "\$ ${cfg[*]}  (cwd: $ROOT)"
    (cd "$ROOT" && "${cfg[@]}") || exit $?
    # reconfigure-always at the call site (SR7 discipline): the source-existence
    # globs are configure-time truth (PIT-189 family)
    echo "\$ cmake --install $bdir --prefix $1  (cwd: $ROOT)"
    (cd "$ROOT" && cmake --install "$bdir" --prefix "$1") || exit $?
}
_ms_cpack_stage_app() {  # $1=staging $2=target $3=brand-arg $4=release(0/1) — L3/L4
    local target=$2 src_root="${MSRTC_OUT_ROOT:-$ROOT/out}/server" bdir="$ROOT/build/packages/$2"
    local oxmgr brand bi cfg
    _msvc_oxmgr_resolve "$target"   # hard gate, same fail-loud message as deploy legs
    oxmgr=$MS_OXMGR_SRC
    local sbt=Debug; [ "$4" = 1 ] && sbt=Release
    # AppTree stages libmediaservo_link.so* from target/<profile>; restore the
    # dev-tree SONAME shim when only build bindings created it on another profile.
    local _prof=debug _major
    [ "$4" = 1 ] && _prof=release
    _major="$(_ms_workspace_version)"; _major="${_major%%.*}"
    _ms_ensure_dev_cdylibs "$ROOT/target/$_prof" "$_major"
    local pkg_dbg=OFF; [ "$4" = 0 ] && pkg_dbg=ON
    cfg=(cmake --preset default -B "$bdir" "-DMEDIASERVO_PKG=$target" "-DMEDIASERVO_APP_TREE=$target" "-DMEDIASERVO_OXMGR_BIN=$oxmgr" "-DMEDIASERVO_PKG_BRAND=$3" "-DMEDIASERVO_PKG_DEBUG=$pkg_dbg")
    if [ "$target" = server ]; then
        if [ ! -f "$src_root/web/index.html" ]; then
            echo "Error: no frontend artifacts in $src_root/web — run build web first (deploy does not trigger builds — D266)" >&2
            exit 2
        fi
        # deploy server's brand chain minus the always-empty staging arm (a fresh
        # staging dir derives nothing): env -> source-tree hunt
        brand="${MEDIASERVO_BRAND:-}"
        [ -n "$brand" ] || brand=$(_ms_derive_brand_server "$src_root/bin")
        cfg+=("-DMEDIASERVO_BRAND=$brand" "-DMEDIASERVO_SERVER_OUT_DIR=$src_root" "-DCMAKE_BUILD_TYPE=$sbt")
    else
        bi="${MEDIASERVO_BRAND:-}"; bi="${bi// /}"  # python .strip() parity (spaces only — single-source env value)
        brand=""
        [ "$bi" = mediaservo ] || brand=$bi
        cfg+=("-DMEDIASERVO_BRAND=$brand" "-DCMAKE_BUILD_TYPE=$sbt")
    fi
    echo "\$ ${cfg[*]}  (cwd: $ROOT)"
    (cd "$ROOT" && "${cfg[@]}") || exit $?
    echo "\$ cmake --install $bdir --prefix $1  (cwd: $ROOT)"
    (cd "$ROOT" && cmake --install "$bdir" --prefix "$1") || exit $?
}
_ms_cpack_pack() {  # $1=staging $2=package_root $3=ver $4=dist — CPack TGZ over
    # the staged tree (design (a)/(c)): wrapper dir + tar name both come from
    # CPACK_PACKAGE_FILE_NAME; symlinks and empty dirs survive (measured). Scratch
    # goes to a temp work dir INSIDE dist (same fs for the move; self-cleans).
    _ms_check cpack "cmake's packaging tool missing — install cmake (>= 3.25)"
    local work rc=0
    work=$(mktemp -d "$4/.cpack-work-XXXXXX")
    cat > "$work/cpack-config.cmake" <<EOF
set(CPACK_GENERATOR "TGZ")
set(CPACK_PACKAGE_NAME "mediaservo")
set(CPACK_PACKAGE_VERSION "$3")
set(CPACK_PACKAGE_DESCRIPTION "MediaServo release package")
set(CPACK_PACKAGE_FILE_NAME "$2")
set(CPACK_INSTALLED_DIRECTORIES "$1;/")
EOF
    echo "\$ cpack --config $work/cpack-config.cmake -B $work  (cwd: $ROOT)"
    (cd "$ROOT" && cpack --config "$work/cpack-config.cmake" -B "$work") || rc=$?
    if [ $rc = 0 ]; then
        mv "$work/$2.tar.gz" "$4/$2.tar.gz" || rc=$?
    fi
    rm -rf "$work"
    [ $rc = 0 ] || exit $rc
}
_ms_reap_dist_daemons() {  # $1=dist $2=staging — staging hygiene: a run against a
    # fresh tree must never leave a daemon whose OXMGR_HOME points into dist
    # (PIT-224 family — auto-spawn during staging init). python finally-parity.
    local pid home comm
    # shellcheck disable=SC2010  # /proc entries are kernel-controlled numeric names; the ls|grep scan idiom is safe here
    for pid in $(ls -1 /proc 2>/dev/null | grep -E '^[0-9]+$'); do
        [ -r "/proc/$pid/environ" ] || continue
        home=$(tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | sed -n 's/^OXMGR_HOME=//p' | head -1)
        case "$home" in "$1"*) ;; *) continue ;; esac
        # race: the pid can vanish between the -r test and the read; a bare
        # $(cat) failure under set -e aborts the whole package verb with rc=1
        # after a SUCCESSFUL tar (measured 2026-12-14). Treat unreadable as gone.
        comm=$(cat "/proc/$pid/comm" 2>/dev/null) || comm=""
        [ -n "$comm" ] || continue
        if [ "$comm" = oxmgr ]; then
            echo "  note: reaping staging-scoped daemon pid=$pid home=$home"
            kill "$pid" 2>/dev/null || true
        fi
    done
    rm -rf "$2"
}
_ms_clean_sdk() {  # S3.4: [--keep N | --all] [--dry-run] [-h]; active-root model (R4)
    local dry=0 keep="" do_all=0
    while [ $# -gt 0 ]; do
        case "$1" in
            -h|--help) echo "usage: mediaservo clean sdk [--keep N | --all] [--dry-run]"
                       echo "  active root = \$MEDIASERVO_SDK_ROOT (default <out>/sdk/<ver>)"
                       echo "  --keep N   keep the latest N semver (X.Y.Z or X.Y.Z-rc.N) versions under <out>/sdk (override unset only)"
                       echo "  --all      clear the active SDK root (override single tree, else <out>/sdk)"
                       echo "  bare       report only; nothing is deleted"; exit 0 ;;
            --dry-run) dry=1; shift ;;
            --keep) keep="${2:-}"; [ -n "$keep" ] || { echo "clean sdk --keep needs a value N" >&2; exit 2; }; shift 2 ;;
            --all) do_all=1; shift ;;
            *) echo "clean sdk: unexpected argument $1" >&2; exit 2 ;;
        esac
    done
    local active
    if [ -n "${MEDIASERVO_SDK_ROOT:-}" ]; then active="$MEDIASERVO_SDK_ROOT"; else active="${MSRTC_OUT_ROOT:-$ROOT/out}/sdk"; fi
    _sdk_guard() {  # $1=path $2=tree|parent
        local p="$1" kind="$2"
        [ -n "$p" ] || { echo "clean sdk: empty root refused" >&2; exit 2; }
        case "$p" in /*) ;; *) echo "clean sdk: root must be absolute: $p" >&2; exit 2 ;; esac
        [ "$p" = "/" ] && { echo "clean sdk: refusing /" >&2; exit 2; }
        case "$p" in *..*) echo "clean sdk: refusing '..' in $p" >&2; exit 2 ;; esac
        if [ "$kind" = parent ]; then
            case "$p" in */sdk) ;; *) echo "clean sdk: version parent must end with /sdk: $p" >&2; exit 2 ;; esac
            case "$p" in "${MSRTC_OUT_ROOT:-$ROOT/out}"/*) ;; *) echo "clean sdk: version parent must be under out: $p" >&2; exit 2 ;; esac
        fi
    }
    if [ -z "$keep" ] && [ "$do_all" = 0 ]; then
        echo "clean sdk: active root = $active (nothing deleted; use --keep N | --all)"; exit 0
    fi
    if [ -n "$keep" ] && [ "$do_all" = 1 ]; then echo "clean sdk: --keep and --all are mutually exclusive" >&2; exit 2; fi
    if [ -n "$keep" ]; then
        [ -n "${MEDIASERVO_SDK_ROOT:-}" ] && { echo "clean sdk --keep: no version set under MEDIASERVO_SDK_ROOT override; use --all" >&2; exit 2; }
        case "$keep" in ''|*[!0-9]*) echo "clean sdk --keep: N must be a positive integer" >&2; exit 2 ;; 0) echo "clean sdk --keep: N must be >= 1" >&2; exit 2 ;; esac
        _sdk_guard "$active" parent
        [ -d "$active" ] || { echo "clean sdk: nothing to delete ($active)"; exit 0; }
        local vers=() d b
        for d in "$active"/*; do
            [ -d "$d" ] || continue
            b=$(basename "$d")
            ms_semver_valid "$b" || continue
            vers+=("$b")
        done
        local total=${#vers[@]}
        if [ "$total" -le "$keep" ]; then echo "clean sdk: $total version(s) <= keep $keep — nothing to delete"; exit 0; fi
        local victim
        for victim in $(printf '%s\n' "${vers[@]}" | ms_semver_sort | head -n "$((total-keep))"); do
            if [ "$dry" = 1 ]; then echo "would delete: $active/$victim"; else echo "deleting: $active/$victim"; rm -rf "${active:?}/$victim"; fi
        done
        exit 0
    fi
    if [ -n "${MEDIASERVO_SDK_ROOT:-}" ]; then _sdk_guard "$active" tree; else _sdk_guard "$active" parent; fi
    [ -e "$active" ] || { echo "clean sdk: nothing to delete ($active)"; exit 0; }
    if [ "$dry" = 1 ]; then echo "would clear: $active"; exit 0; fi
    echo "clearing: $active"; rm -rf "${active:?}"; exit 0
}
_ms_host_plat_arch() {  # echo "<plat> <arch>" normalized like MediaServoPack.cmake
    local plat arch
    case "$(uname -s)" in
        Linux) plat=linux ;;
        Darwin) plat=darwin ;;
        MINGW*|MSYS*|CYGWIN*) plat=win32 ;;
        *) plat="$(uname -s | tr '[:upper:]' '[:lower:]')" ;;
    esac
    arch="$(uname -m)"
    case "$arch" in
        x86_64|amd64) arch=amd64 ;;
        aarch64|arm64) arch=arm64 ;;
    esac
    echo "$plat $arch"
}
_ms_tar_wrapped() {  # $1=out $2=wrapper $3=root $4..=items — versioned top-level dir
    local out="$1" wrapper="$2" root="$3"; shift 3
    tar czf "$out" --transform "s|^|$wrapper/|S" -C "$root" "$@" || return $?
}
_ms_package_sdk() {  # $1=dist $2=brand $3=release $4=only-lang $5=allow-dirty  (S5)
    # shortcut: interim per-leg tar; R6 ecosystem-native formats (wheel/npm/.so tar) are the refinement.
    local dist="$1" brand="$2" only_lang="$4" dirty="${5:-0}"
    local ver; ver=$(_ms_workspace_version)
    local root="${MEDIASERVO_SDK_ROOT:-${MSRTC_OUT_ROOT:-$ROOT/out}/sdk/$ver}"
    local subdir=""
    if [ -n "$only_lang" ]; then
        . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null
        sdk_is_package_lang "$only_lang" || { echo "package sdk --only: invalid choice '$only_lang' (choose from: $SDK_PACKAGE_LEGS)" >&2; exit 2; }
        case "$only_lang" in c|cxx) echo "WARN: package sdk --only $only_lang is deprecated; use --only native (alias stays one version cycle)" >&2 ;; esac
        only_lang="$(sdk_leg_for_lang "$only_lang")"
        [ -f "$root/manifest.d/$only_lang.json" ] || { echo "package sdk --only $only_lang: shard missing — build/deploy that leg first" >&2; exit 1; }
    else
        [ -f "$root/MANIFEST.json" ] || { echo "package sdk: no MANIFEST.json — run a full 'deploy sdk' first" >&2; exit 1; }
        local complete; complete=$(python3 -c "import json;print(json.load(open('$root/MANIFEST.json'))['complete'])" 2>/dev/null)
        if [ "$complete" != "True" ]; then
            if [ "$dirty" = 1 ]; then subdir="dirty"; else
                echo "package sdk: MANIFEST complete=false (missing/dirty legs) — run full 'deploy sdk'; --allow-dirty for a dirty pkg; --only <lang> for partial dev" >&2; exit 1
            fi
        fi
    fi
    [ -n "$dist" ] || dist="${MSRTC_OUT_ROOT:-$ROOT/out}/packages"
    [ -n "$subdir" ] && dist="$dist/$subdir"
    mkdir -p "$dist"
    local base="${brand:-${MEDIASERVO_BRAND:-mediaservo}}-sdk"; [ -n "$only_lang" ] && base="$base-$only_lang"; [ -n "$subdir" ] && base="$base-dirty"
    local _pa; _pa="$(_ms_host_plat_arch)"; local plat="${_pa% *}" arch="${_pa#* }"
    case "$only_lang" in
        python)
            local whl; whl=$(ls "$root"/python/wheel/*.whl 2>/dev/null | head -1)
            [ -n "$whl" ] || { echo "package sdk --only python: no wheel under $root/python/wheel" >&2; exit 1; }
            cp "$whl" "$dist/"; echo "✓ packaged: $dist/$(basename "$whl") (wheel)"; return 0 ;;
        node)
            local nt="$dist/${base}-$ver-${plat}-${arch}.tgz"
            _ms_tar_wrapped "$nt" "${base}-${ver}-${plat}-${arch}" "$root" node \
                || { echo "package sdk --only node: tar failed" >&2; exit 1; }
            echo "✓ packaged: $nt (node tgz, versioned wrapper)"; return 0 ;;
        web)
            local wt; wt=$(ls "$root"/web/*.tgz 2>/dev/null | head -1)
            [ -n "$wt" ] || { echo "package sdk --only web: no tarball under $root/web" >&2; exit 1; }
            cp "$wt" "$dist/"; echo "✓ packaged: $dist/$(basename "$wt") (web tgz)"; return 0 ;;
    esac
    local out="$dist/${base}-$ver-${plat}-${arch}.tar.gz"
    local tdirs present="" d
    if [ -n "$only_lang" ]; then
        tdirs="include lib bin docs examples licenses"
    else
        tdirs="include lib bin docs examples licenses manifest.d MANIFEST.json python node web"
    fi
    for d in $tdirs; do [ -e "$root/$d" ] && present="$present $d"; done
    [ -n "$present" ] || { echo "package sdk: nothing to pack under $root" >&2; exit 1; }
    # ABI ceiling (2026-12-14, ruling 38): SDK .so files carry the same C++
    # bridge as the host bins; a consumer linking them inherits every version
    # demand. Scan only the items that go into the tar.
    local _sd_scan=(); for d in $present; do _sd_scan+=("$root/$d"); done
    if ! bash "$ROOT/scripts/gate-abi-ceiling.sh" "${_sd_scan[@]}"; then
        echo "Error: package sdk: ABI ceiling exceeded — refusing to ship $out (see scripts/gate-abi-ceiling.sh)." >&2
        exit 1
    fi
    _ms_tar_wrapped "$out" "${base}-${ver}-${plat}-${arch}" "$root" $present \
        || { echo "package sdk: tar failed" >&2; exit 1; }
    echo "✓ packaged: $out (versioned wrapper, from $root)"
}
_ms_package() {  # $1=target $2=dist $3=brand $4=release(0/1)
    case "$1" in host|server|bindings|sdk-field|sdk-client|sdk) ;; *) echo "package: argument target: invalid choice: '$1' (choose from 'host', 'server', 'bindings', 'sdk-field', 'sdk-client', 'sdk')" >&2; exit 2 ;; esac
    _ms_package_version_guard "package $1" || exit 1
    local _pkg_brand="${3:-${MEDIASERVO_BRAND:-}}"   # ruling 5: --brand > env > cmake default
    if [ "$1" = sdk ]; then _ms_package_sdk "$2" "$3" "$4" "${5:-}" "${6:-0}"; return $?; fi
    if [ "$1" = bindings ]; then echo 'WARN: target `bindings` renamed to `sdk-field` (F12 dual-half split; this alias stays for one version cycle)' >&2; fi
    # J4: host and sdk-field packages carry the viewer only when the build machine has
    # the X11 dev headers; otherwise the package carries the console/TUI tools (WARN).
    if [ "$1" = host ] || [ "$1" = sdk-field ] || [ "$1" = bindings ]; then
        _ms_ensure_viewer "$4" || exit 1
    fi
    # sdk-field stages from out/bindings; refresh it when the assembly predates the tools.
    if [ "$1" = sdk-field ] || [ "$1" = bindings ]; then
        local _sdkout="${MSRTC_OUT_ROOT:-$ROOT/out}/bindings"
        if [ ! -x "$_sdkout/bin/mediaservo-framebus-stats" ] || [ ! -x "$_sdkout/bin/mediaservo-framebus-top" ]; then
            echo "[package] SDK tree lacks the FrameBus tools — refreshing bindings assembly" >&2
            _ms_build_bindings "$4" || exit $?
        fi
    fi
    local ver; ver=$(_ms_crate_version "$(_ms_target_crate "$1")")
    # C43(8) release-integrity guard: Cargo.toml differs from HEAD while git is
    # available -> the packaged version has no git anchor (no tag to attach, same
    # family as the v0.1.8.2 floating-number incident) — WARN without blocking
    # (debug packages may be dirty).
    if _ms_git_out log -1 --format=%s >/dev/null 2>&1; then
        if ! _ms_git_out diff --quiet HEAD -- Cargo.toml crates/mediaservo-host/Cargo.toml crates/mediaservo-server/Cargo.toml crates/mediaservo-field/Cargo.toml crates/mediaservo-client/Cargo.toml >/dev/null 2>&1; then
            echo "WARN: Cargo.toml has uncommitted changes carrying version $ver — before release: commit the bump + tag v$ver (this package's CHANGES header version has no git anchor)" >&2
        fi
    fi
    local dist="${2:-${MSRTC_OUT_ROOT:-$ROOT/out}/packages}" package_root="" rc=0
    mkdir -p "$dist"
    local staging; staging=$(mktemp -d "$dist/ms-$1-pkg-XXXXXX")
    if [ "$1" = host ] || [ "$1" = server ]; then
        _ms_cpack_stage_app "$staging" "$1" "$_pkg_brand" "$4" || rc=$?
    else
        _ms_cpack_stage_sdk "$staging" "$1" "$_pkg_brand" || rc=$?
    fi
    if [ $rc = 0 ]; then
        # naming + layout owner = cmake (package-root.txt readback; the
        # platform/arch formula lives in MediaServoPack.cmake)
        package_root=$(cat "$ROOT/build/packages/$1/package-root.txt")
        _ms_cpack_pack "$staging" "$package_root" "$ver" "$dist" || rc=$?
    fi
    if [ $rc = 0 ]; then
        local out="$dist/$package_root.tar.gz"
        # ABI ceiling (2026-12-14): the 0.1.5 package shipped bins demanding
        # GLIBCXX_3.4.29 and died on Ubuntu 20.04 while looking fine on the
        # build box (the package carried its own libstdc++, so RUNPATH hid it).
        # Hard block for every bare-metal target this function stages (host,
        # sdk-field, sdk-client; also the deprecated `bindings` alias): a
        # wrong-toolchain package must never reach users, and the sdk .so files
        # carry the same C++ bridge as the bins (ruling 38). `server` is the
        # documented exception — it ships inside its own container image
        # (doc25 §10: "server family = self-contained container"), so the 20.04 ceiling does not apply.
        # Falls through to the shared reap + non-zero exit below.
        if [ "$1" != server ] && ! bash "$ROOT/scripts/gate-abi-ceiling.sh" "$staging"; then
            echo "Error: package $1: ABI ceiling exceeded — the artifacts above cannot load on Ubuntu 20.04." >&2
            echo "  Likely cause: the C++ bridge was built by conda's gcc 14 instead of the system gcc 10" >&2
            echo "  (check CC/CXX in cmake/MediaServoDeployTargets.cmake _goods_env). Refusing to ship $out." >&2
            rm -f "$out"
            rc=1
        fi
        if [ $rc = 0 ]; then
            echo "✓ packaged: $out ($(( $(stat -c%s "$out") / 1024 )) KiB)"
            echo "  top-level dir: $package_root/"
            echo "  contents: $(cd "$staging" && ls -1 | sort | paste -sd, - | sed 's/,/, /g')"
        fi
    fi
    _ms_reap_dist_daemons "$dist" "$staging"
    [ $rc = 0 ] || exit $rc
}
# =============================================================================
# D303/Q4 -- one set per tag; every older sibling set gets a SUPERSEDED marker
# ("newest wins"). Nothing is ever deleted: the old tar IS the offline rollback.
# =============================================================================
_ms_mark_superseded() {  # <dist> <brand> <tag just packaged>
    ms_superseded_mark "$@"
}

_ms_package_version_guard() {  # <what> — all package verbs require an unpublished-core RC
    local what="${1:-package}" ver
    ver="$(_ms_workspace_version)"
    ms_require_rc_version "$ver" "$what" || return 1
    if ! ms_candidate_core_allowed "$ver" "$ROOT/CHANGELOG.md"; then
        echo "ERROR: $what: candidate $ver repeats an already released core (CHANGELOG.md has ## v${ver%%-*}); bump to the next unpublished core (e.g. X.Y.Z-rc.1)." >&2
        return 1
    fi
}

# =============================================================================
# B3.6 (container-build-rework) -- package image: offline site artifact set.
# docker save (dual tag version+latest) + sha256 manifest + compose + .env
# template + site runbook. Site: docker load -> cp .env.example .env (fill) ->
# docker compose --env-file .env up -d. No registry dependency (R0 publish
# deferred); the tarball IS the delivery channel for restricted offline sites.
# =============================================================================
_ms_package_image() {
    local dist="" packages="" tag="" brand
    brand="$(_ms_image_brand)"   # env (parent injects) > out-tree derivation > mediaservo
    _ms_require_tag "$brand" "brand" || return 2
    while [ $# -gt 0 ]; do
        case "$1" in
            --dist) dist="${2:?package image --dist needs a value}"; shift 2 ;;
            --packages) packages="${2:?package image --packages needs a value}"; shift 2 ;;
            --tag) tag="${2:?package image --tag needs a value}"; shift 2 ;;
            --brand) brand="${2:?package image --brand needs a value}"; shift 2 ;;
            -h|--help)
                cat <<'PIEOF'
usage: mediaservo package image [--dist DIR] [--packages DIR] [--tag TAG] [--brand NAME]

Offline site artifact set (container-build-rework B3.6):
  <brand>-server-<tag>.tar   docker save image (dual tag: <tag> + latest)
  SHA256SUMS                 sha256 manifest of the tarball
  MANIFEST                   artifact identity: tag, tar sha256, image os/arch, image
                             Id, git sha/dirty, parent sha/dirty, builder Id, time
  docker-compose.yml         prod compose (tree image, R12/R15/R16)
  .env.example               four-var contract template (fill -> .env)
  verify-deploy.sh           self-check: package tag vs .env TAG vs running image
  DEPLOY-MANUAL.md           deployment engineer manual (install/tuning/drill)
  OPS-MANUAL.md              ops manual (load/up/verify/day-2/troubleshoot/rollback)
  --dist DIR       image working-set directory (default <out-root>/images); the
                   set lands in <dist>/<brand>-server-image-<tag>/ (one folder per
                   tag — hand that folder to the site as-is; older sets carry a
                   SUPERSEDED marker — "newest" = highest version, not newest file)
  --packages DIR   compressed archive directory (default <out-root>/packages); the
                   folder set is also written as
                   <brand>-server-image-<tag>-<os>-<arch>.tar.gz (os/arch from the
                   image, .env excluded) so packages/ stays pure archives
  --tag TAG        image tag (default: workspace version — C43/D303 single source;
                   must be an RC X.Y.Z-rc.N whose core is not already released)
  --brand NAME     image brand (default MEDIASERVO_BRAND or mediaservo)
Requires an RC workspace version X.Y.Z-rc.N; formal X.Y.Z is refused.
Site: docker load -i <tar> && cp .env.example .env (fill) && docker compose --env-file .env up -d
PIEOF
                return 0 ;;
            *) echo "package image: unexpected argument $1" >&2; return 2 ;;
        esac
    done
    [ -n "$dist" ] || dist="${MSRTC_OUT_ROOT:-$ROOT/out}/images"
    [ -n "$packages" ] || packages="${MSRTC_OUT_ROOT:-$ROOT/out}/packages"
    # D303/Q7: the default tag comes from the tree only. "Snapshot whatever is
    # running" is an explicit --tag, not a default: docker inspect matches stopped
    # containers too, and a stale tag would refresh an old folder in place.
    _ms_package_version_guard "package image" || return 1
    [ -n "$tag" ] || tag=$(_ms_workspace_version)
    ms_require_rc_version "$tag" "package image" || return 1
    if ! ms_candidate_core_allowed "$tag" "$ROOT/CHANGELOG.md"; then
        echo "ERROR: package image: tag $tag repeats an already released core (CHANGELOG.md has ## v${tag%%-*}); use the next unpublished RC core." >&2
        return 1
    fi
    _ms_require_tag "$tag" "package image" || return 1
    local image="${brand}-server:${tag}"
    docker image inspect "$image" >/dev/null 2>&1 || { echo "Error: image $image absent — build it first (docker/server/Dockerfile / build image prod)" >&2; return 1; }
    # D303/Q1: the same gate on the release path — a drifted pin must stop the run
    # before `docker save` writes 250MB (R5=A: reuse the config-validate precedent).
    if ! (cd "$ROOT" && cargo build -q -p mediaservo-gates); then
        echo "Error: cannot build mediaservo-gates (release-pins face) — cargo available / pixi activated?" >&2
        return 1
    fi
    "$(_ms_cargo_target_base)/debug/mediaservo-gates" release-pins --root "$ROOT" || return 1
    mkdir -p "$dist"
    # One wrapper dir per artifact set: the multi-file image set isolates inside
    # --dist — no mixing with the native release tarballs (host/server/sdk land
    # flat in the same out/packages) and no cross-tag collisions (SHA256SUMS
    # always matches its own set; re-runs of the same tag refresh in place).
    local abs; abs="$(cd "$dist" && pwd)/${brand}-server-image-${tag}"
    local tar="${brand}-server-${tag}.tar"
    # D303/Q2: refuse before docker save (never write 250MB and then stop), and
    # never delete the file — it may be the only copy of the site's PSK / admin
    # password. A drill belongs in a COPY of the set (see DEPLOY-MANUAL).
    if [ -f "$abs/.env" ]; then
        echo "ERROR: $abs/.env is site secrets and is never part of the artifact set." >&2
        echo "       Move it away, or drill in a copy of this folder, then re-run." >&2
        return 1
    fi
    mkdir -p "$abs"
    # dual tag (version pin + latest floating; rollback = re-pin the old tag)
    docker tag "$image" "${brand}-server:latest"
    echo "\$ docker save $image ${brand}-server:latest -> $abs/$tar"
    # Atomic replace: a failed/interrupted save must never clobber the previous
    # good tar (that tar is the site's only offline rollback copy).
    docker save -o "$abs/$tar.tmp" "$image" "${brand}-server:latest" \
        || { rm -f "$abs/$tar.tmp"; return 1; }
    mv -f "$abs/$tar.tmp" "$abs/$tar"
    (cd "$abs" && sha256sum "$tar" > SHA256SUMS) || return $?
    cp "$ROOT/docker-compose.yml" "$abs/docker-compose.yml"
    cp "$ROOT/.env.example" "$abs/.env.example"
    # The shipped pin must match the tag this set was built for. Copying the tracked
    # template alone let a 0.1.4 package ship `TAG=0.1.3` (the site then loads the tar
    # under 0.1.4 and compose looks for an image that is not in it -- or, if the old tag
    # is still loaded, silently runs the previous build). Stamp it, never trust the template.
    sed -i "s/^TAG=.*/TAG=${tag}/" "$abs/.env.example"
    grep -qxF "TAG=${tag}" "$abs/.env.example" \
        || { echo "ERROR: .env.example TAG stamp failed (expected TAG=${tag})" >&2; return 1; }
    # Two role-facing manuals ship with the set (English; brand-rendered below):
    # DEPLOY-MANUAL = deployment engineer (install/tuning/firewall/offline drill);
    # OPS-MANUAL = day-2 operations (load/up/verify/logs/backup/troubleshoot/rollback).
    local _miss=""
    if [ -f "$ROOT/docs/modules/34-site-deployment.md" ]; then
        cp "$ROOT/docs/modules/34-site-deployment.md" "$abs/DEPLOY-MANUAL.md"
    else _miss="34-site-deployment.md"; fi
    if [ -f "$ROOT/docs/modules/35-container-ops-manual.md" ]; then
        cp "$ROOT/docs/modules/35-container-ops-manual.md" "$abs/OPS-MANUAL.md"
    else _miss="$_miss 35-container-ops-manual.md"; fi
    if [ -f "$ROOT/scripts/verify-deploy.sh" ]; then
        cp "$ROOT/scripts/verify-deploy.sh" "$abs/verify-deploy.sh"
        chmod +x "$abs/verify-deploy.sh"
    else _miss="$_miss scripts/verify-deploy.sh"; fi
    [ -z "$_miss" ] || echo "WARN: manual(s) absent — artifact set incomplete:$_miss" >&2
    # Brand-render the delivery text artifacts so the set matches the packaged
    # image's brand. Two source authorings, two render directions:
    #  - compose/.env are mediaservo-authored (neutral machinery): s/mediaservo/<brand>/g.
    #  - the delivery manuals are msrtc-authored (msrtc site delivery docs; the
    #    in-container OS user stays mediaservo): s/msrtc/<brand>/g.
    # Title-case MediaServo (product name) is preserved by both (case-sensitive).
    local _f
    if [ "$brand" != mediaservo ]; then
        for _f in docker-compose.yml .env.example; do
            [ -f "$abs/$_f" ] && sed -i "s/mediaservo/${brand}/g" "$abs/$_f"
        done
    fi
    # Never ship a filled .env: the set is "hand this folder to the site as-is", and a
    # leftover site-drill .env carries the bootstrap admin password + PSK. The packaging
    # only ever writes .env.example; the refuse check above already ran before docker save.
    if [ "$brand" != msrtc ]; then
        for _f in DEPLOY-MANUAL.md OPS-MANUAL.md; do
            [ -f "$abs/$_f" ] && sed -i "s/msrtc/${brand}/g" "$abs/$_f"
        done
    fi
    # D303/B4: artifact identity. The tag is mutable; the tar sha256 and the image
    # Id are not. Parent fields exist because the build consumes pinned 3rdparty
    # trees OUTSIDE this submodule (--build-context) — the submodule sha alone
    # cannot reproduce the image.
    local image_id image_revision image_os image_arch tar_sha rev git_sha sub_dirty parent_sha parent_dirty builder_id
    image_id="$(docker image inspect --format '{{.Id}}' "$image" 2>/dev/null || echo unknown)"
    image_os="$(docker image inspect --format '{{.Os}}' "$image" 2>/dev/null || echo unknown)"
    image_arch="$(docker image inspect --format '{{.Architecture}}' "$image" 2>/dev/null || echo unknown)"
    # The revision the IMAGE claims it was built from (Dockerfile label) — the
    # tree state below is "what the packager saw", not necessarily build time.
    image_revision="$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$image" 2>/dev/null || echo unknown)"
    tar_sha="$(awk '{print $1}' "$abs/SHA256SUMS")"
    rev="$(_ms_rev "$ROOT")"
    git_sha="${rev%-dirty}"; sub_dirty=false; [ "$rev" = "$git_sha" ] || sub_dirty=true
    if [ "$git_sha" = unknown ]; then sub_dirty=unknown; fi
    rev="$(_ms_rev "$ROOT/../.." 3rdparty)"
    parent_sha="${rev%-dirty}"; parent_dirty=false; [ "$rev" = "$parent_sha" ] || parent_dirty=true
    if [ "$parent_sha" = unknown ]; then parent_dirty=unknown; fi
    # image_revision is the BUILD-time commit; git_sha/dirty is the packager's tree.
    # A mismatch means this tar was not built from the tree being packaged.
    if [ "$image_revision" != "$git_sha" ] && [ "$image_revision" != "$git_sha-dirty" ]; then
        echo "WARN: image revision ($image_revision) != packaging tree ($git_sha) — this tar may not be built from the current tree" >&2
    fi
    builder_id="$(docker image inspect --format '{{.Id}}' "${brand}-builder:v1" 2>/dev/null || echo unknown)"
    {
        echo "tag=$tag"
        echo "tar=$tar"
        echo "tar_sha256=$tar_sha"
        echo "os=$image_os"
        echo "arch=$image_arch"
        echo "image_id=$image_id"
        echo "image_revision=$image_revision"
        echo "git_sha=$git_sha"
        echo "dirty=$sub_dirty"
        echo "parent_sha=$parent_sha"
        echo "parent_dirty=$parent_dirty"
        echo "builder_image_id=$builder_id"
        echo "build_time=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    } > "$abs/MANIFEST"
    # Ruling 3: working set in images/, pure archive in packages/ (arch-named,
    # .env excluded). The folder is the drill/handoff unit; the tar.gz is the
    # transport unit that keeps packages/ archive-only.
    mkdir -p "$packages"
    local pkg="${brand}-server-image-${tag}-${image_os}-${image_arch}.tar.gz"
    echo "\$ tar czf $packages/$pkg -C $dist ${brand}-server-image-${tag} (exclude .env)"
    tar czf "$packages/$pkg" --exclude="${brand}-server-image-${tag}/.env" \
        -C "$dist" "${brand}-server-image-${tag}" || return $?
    _ms_mark_superseded "$dist" "$brand" "$tag"
    echo "✓ packaged image artifact set: $abs"
    echo "  archive:  $packages/$pkg ($(( $(stat -c%s "$packages/$pkg") / 1024 / 1024 )) MiB, os=$image_os arch=$image_arch)"
    echo "  image:    $image (+ latest), $(( $(stat -c%s "$abs/$tar") / 1024 / 1024 )) MiB tar"
    echo "  manifest: SHA256SUMS + MANIFEST"
    echo "  manuals:  DEPLOY-MANUAL.md (deploy) + OPS-MANUAL.md (ops)"
    echo "  verify:   ./verify-deploy.sh"
    echo "  site:     docker load -i $tar && cp .env.example .env (fill) && docker compose --env-file .env up -d"
}

# sr8 P3 -- GUI dependency face: the SDL3 install prefix is an EXPLICIT-
# VERB artifact (configure never builds, H2). The ImGui wrapper is consumer-
# compiled (fetch_only recipe) and needs no verb. This seven-header probe is the
# SYSTEM lane only: every GUI command must go through _ms_gui_resolve_supply
# (gui-deps-supply §5.1) instead of calling it directly (keep the list aligned
# with cmake/MediaServoGuiDeps.cmake).
_ms_x11_headers_present() {
    local h
    for h in X11/Xlib.h X11/XKBlib.h X11/extensions/Xfixes.h X11/extensions/XInput2.h \
             X11/extensions/Xrandr.h X11/Xcursor/Xcursor.h X11/extensions/Xext.h; do
        [ -f "/usr/include/$h" ] || return 1
    done
    return 0
}
# The pixi gui-deps environment carries the same headers under <env>/include.
# Path override exists for tests and for a relocated env (no pixi invocation here:
# the resolver is side-effect free by contract).
_ms_gui_pixi_x11_present() {
    local dir="${MEDIASERVO_GUI_DEPS_PIXI_ENV_DIR:-$ROOT/.pixi/envs/${MEDIASERVO_GUI_DEPS_PIXI_ENV:-gui-deps}}"
    local h
    [ -d "$dir" ] || return 1
    for h in X11/Xlib.h X11/XKBlib.h X11/extensions/Xfixes.h X11/extensions/XInput2.h \
             X11/extensions/Xrandr.h X11/Xcursor/Xcursor.h X11/extensions/Xext.h; do
        [ -f "$dir/include/$h" ] || return 1
    done
    return 0
}
# G0 (gui-deps-supply §5.1): the ONE supply decision. Precedence: --supply >
# MEDIASERVO_GUI_SUPPLY > MEDIASERVO_GUI_DEPS_PROVIDER (compat) > auto probe.
# Sets _MS_GUI_SUPPLY (system|pixi|none), _MS_GUI_PROVIDER (none|system|pixi) and
# _MS_GUI_SUPPLY_REASON, prints the one-line contract once, and NEVER installs or
# rewrites a cache. "none" is a normal answer (exit 0): the caller decides between
# skipping (all/deploy/package) and refusing (explicit viewer build).
_MS_GUI_SUPPLY=""; _MS_GUI_PROVIDER=""; _MS_GUI_SUPPLY_REASON=""
_ms_gui_resolve_supply() {  # $1 = --supply value (auto|system|pixi), empty = unset
    [ -n "$_MS_GUI_SUPPLY" ] && return 0   # resolve once per command
    local want="" src=""
    if [ -n "${1:-}" ]; then
        want="$1"; src="--supply"
    elif [ -n "${MEDIASERVO_GUI_SUPPLY:-}" ]; then
        want="$MEDIASERVO_GUI_SUPPLY"; src="MEDIASERVO_GUI_SUPPLY"
    elif [ -n "${MEDIASERVO_GUI_DEPS_PROVIDER:-}" ]; then
        src="MEDIASERVO_GUI_DEPS_PROVIDER"
        case "$MEDIASERVO_GUI_DEPS_PROVIDER" in
            pixi) want=pixi ;;
            none|system) want=system ;;
            *) _MS_GUI_SUPPLY=none; _MS_GUI_PROVIDER=none
               _MS_GUI_SUPPLY_REASON="$src='$MEDIASERVO_GUI_DEPS_PROVIDER' is not none|system|pixi"
               echo "[gui] supply=none provider=none reason=$_MS_GUI_SUPPLY_REASON" >&2
               return 2 ;;
        esac
    else
        want=auto; src="auto"
    fi
    case "$want" in
        auto|system|pixi) ;;
        *) _MS_GUI_SUPPLY=none; _MS_GUI_PROVIDER=none
           _MS_GUI_SUPPLY_REASON="$src='$want' is not auto|system|pixi"
           echo "[gui] supply=none provider=none reason=$_MS_GUI_SUPPLY_REASON" >&2
           return 2 ;;
    esac
    local supply=none provider=none reason=""
    case "$want" in
        system)
            if _ms_x11_headers_present; then
                supply=system; provider=none; reason="$src=system"
            else
                reason="$src=system but /usr/include lacks the X11 dev headers"
            fi ;;
        pixi)
            if _ms_gui_pixi_x11_present; then
                supply=pixi; provider=pixi; reason="$src=pixi"
            else
                reason="$src=pixi but the gui-deps pixi env has no X11 headers (pixi install -e gui-deps)"
            fi ;;
        auto)
            if _ms_x11_headers_present; then
                supply=system; provider=none; reason="auto: system X11 dev headers"
            elif _ms_gui_pixi_x11_present; then
                supply=pixi; provider=pixi; reason="auto: pixi gui-deps X11 headers"
            else
                reason="auto: no system X11 headers and no gui-deps pixi env"
            fi ;;
    esac
    _MS_GUI_SUPPLY=$supply; _MS_GUI_PROVIDER=$provider; _MS_GUI_SUPPLY_REASON=$reason
    echo "[gui] supply=$supply provider=$provider reason=$reason" >&2
    return 0
}
_ms_pixi_present() {
    command -v pixi >/dev/null 2>&1 && return 0
    [ -x "$HOME/.pixi/bin/pixi" ]
}
# Explicit-viewer gate (2026-11-30, J3): `build example framebus_viewer` refuses to
# produce a binary that cannot open a window. Every other entry (all-examples, deploy,
# package) skips the viewer with a WARN instead (J4).
# T6: the one C++20 capability probe (ruling 39=B / 42=A). MUST be the same
# compiler the deploy goods leg injects (CC/CXX in MediaServoDeployTargets.cmake,
# default /usr/bin/g++). Probing CMake's CMAKE_CXX_COMPILER instead would test
# conda's gcc 14 and always pass while the real build dies (PIT-312).
_ms_cxx20_probe() {  # 0 = compiles C++20, 1 = cannot (or missing)
    printf '#include <string>\nint main(){std::string s;return (int)s.size();}\n' \
        | "${MEDIASERVO_DEPLOY_CXX:-/usr/bin/g++}" -std=c++20 -fsyntax-only -x c++ - >/dev/null 2>&1
}
_ms_cxx20_hint() {
    # Ruling 43=B: the remedy is per platform — 20.04 needs gcc 10 installed,
    # newer releases already ship a C++20 compiler, Jetson already has one.
    local ver="" arch remedy
    local cxx="${MEDIASERVO_DEPLOY_CXX:-/usr/bin/g++}"
    arch="$(uname -m)"
    if [ -r /etc/os-release ]; then
        # shellcheck disable=SC1091
        ver="$(. /etc/os-release && echo "${VERSION_ID:-}")"
    fi
    case "$arch:$ver" in
        aarch64:*|arm64:*)
            remedy="This is an aarch64 host (Jetson). The JetPack system toolchain is
  normally gcc 10.5 and already supports C++20 — check whether it was replaced:
    ls -l /usr/bin/g++ && update-alternatives --query g++ | head" ;;
        *:20.*)
            remedy="Ubuntu 20.04 ships gcc 9 by default (no C++20). Install gcc 10 and switch:
    sudo apt install -y g++-10 gcc-10
    sudo update-alternatives --install /usr/bin/g++ g++ /usr/bin/g++-10 100
    sudo update-alternatives --auto g++
  (--install registers it; --auto returns the group to automatic mode so apt
   upgrades do not snap /usr/bin/g++ back to gcc 9.)" ;;
        *)
            remedy="This distro's default g++ should already support C++20 (22.04 ships gcc 11,
  24.04 ships gcc 13), so /usr/bin/g++ may have been switched to an old gcc:
    ls -l /usr/bin/g++ && update-alternatives --query g++
    sudo update-alternatives --auto g++     # return to the packaged default" ;;
    esac
    cat >&2 <<EOF
Error: the host C++ bridge needs a compiler that supports C++20, and
       \`$cxx\` here cannot compile it ($("$cxx" -dumpversion 2>/dev/null || echo "not found")).
       The deploy goods leg compiles the C++ bridge with /usr/bin/g++ on purpose
       (so artifacts stay loadable on Ubuntu 20.04), so this must be fixed at the
       system compiler — conda's gcc would compile but demand GLIBCXX_3.4.29+.
  $remedy
  Diagnose any time:  ./msrtc.sh doctor --fix-toolchain
                      (or ./mediaservo.sh doctor --fix-toolchain inside 3rdparty/MediaServo)
EOF
}
_ms_viewer_x11_hint() {
    cat >&2 <<'EOF'
Error: the framebus viewer needs X11 (a binary built without it dies at runtime:
       "SDL_Init(video) failed: No available video device").
  Install the X11 dev group (Debian/Ubuntu):
    sudo apt install libx11-dev libxfixes-dev libxi-dev libxrandr-dev libxcursor-dev libxext-dev libxkbcommon-dev
  Or use the pixi X11 fill:
    pixi install -e gui-deps
    ./mediaservo.sh build gui-deps --provider pixi
EOF
}
_ms_viewer_gate() {  # 0 = explicit viewer build may proceed; 1 = refuse (no supply)
    _ms_gui_resolve_supply "${_MS_GUI_SUPPLY_CLI:-}"
    [ "$_MS_GUI_SUPPLY" != none ] && return 0
    _ms_viewer_x11_hint
    echo "       reason: $_MS_GUI_SUPPLY_REASON" >&2
    return 1
}
_ms_build_eco_deps() {  # $1=release(0/1) $2=ecosystem(vcpkg|conan) $3=pkg $4=generate(0/1)
    # sr8 P7c: the dev-only ecosystem intake leg. The ACQUIRE axis (--ecosystem)
    # is a different thing from the BUILD-time axis (--provider), so the two
    # never combine, and the lane has no desktop profile to speak of (SDL3 and
    # imgui stay on provider "source": patch/branch, O-13/M5).
    local release=$1 eco=$2 pkg=$3 gen=$4
    local bt=Debug; [ "$release" = 1 ] && bt=Release
    if [ -z "$pkg" ]; then
        echo "[gui-deps] --ecosystem needs --pkg <name> (the recipe and the pin island are named after it)" >&2; return 2
    fi
    local rec="$ROOT/cmake/gui-deps/recipes/$pkg-$eco.json"
    if [ ! -f "$rec" ]; then
        echo "[gui-deps] no recipe cmake/gui-deps/recipes/$pkg-$eco.json (existing: $(ls "$ROOT/cmake/gui-deps/recipes" 2>/dev/null | sed 's/\.json$//' | tr '\n' ' '))" >&2; return 2
    fi
    local anchor="${MSRTC_BUILD_ROOT:-$ROOT/build}/3rdparty/ecosystem"
    local gargs=(); [ "$gen" = 1 ] && gargs=(-DGENERATE=ON)
    echo "[gui-deps] ecosystem=$eco pkg=$pkg config=$bt generate=$gen anchor=$anchor"
    (cd "$ROOT" && "${_MS_STRIP_ENV[@]}" "$(_ms_bridge_env)" \
        cmake -DECOSYSTEM="$eco" -DPKG="$pkg" -DBUILD_TYPE="$bt" -DWORK_DIR="$anchor/$pkg-$eco" \
              "${gargs[@]}" -P "$ROOT/cmake/gui-deps/ecosystem.cmake") || exit $?
}

_ms_build_gui_deps() {  # $1=release(0/1) $2=provider(none|system|pixi) $3=pixi-env
    local release=$1 provider=${2:-none} pixi_env=${3:-gui-deps}
    local bt=Debug; [ "$release" = 1 ] && bt=Release
    # J1: one desktop profile only. The headless profile (dummy-only SDL) is retired —
    # it was the source of the "profile=desktop but x11 unavailable" incident.
    local profile=linux-desktop
    case "$provider" in none|system|pixi) ;; *) echo "[gui-deps] unknown --provider '$provider' (none|system|pixi)" >&2; return 2 ;; esac
    # System-fixed tools (F25 discipline): the SDL child configure runs under
    # the sanitized PATH, so a ninja that only lives in the activated pixi env
    # would vanish there (measured: project() then dies with a misleading
    # "CMAKE_C_COMPILER not set"). Pin absolute paths; ninja only if SYSTEM.
    local gen="" mk=""
    if [ -x /usr/bin/ninja ]; then gen=Ninja; mk=/usr/bin/ninja
    elif [ -x /usr/bin/make ]; then gen="Unix Makefiles"; mk=/usr/bin/make
    else echo "[gui-deps] neither /usr/bin/ninja nor /usr/bin/make found -- the SDL build needs a generator" >&2; return 1; fi
    # F10 dual-track: the shell resolves MSRTC_BUILD_ROOT here; the CMake side
    # pins the same default from the repo root (no env reads there).
    # J1: provider identity rides the work-dir suffix (`sdl3` / `sdl3-pixi`); the
    # retired profile segment is gone, so the import path has exactly one candidate.
    local anchor="${MSRTC_BUILD_ROOT:-$ROOT/build}/3rdparty"
    local ptag=""
    [ "$provider" != "none" ] && ptag="-$provider"
    local provargs=()
    if [ "$provider" = "pixi" ]; then
        # the explicit-compiler discipline (r4 C1): the system pair, absolute
        if [ ! -x /usr/bin/cc ] || [ ! -x /usr/bin/c++ ]; then
            echo "[gui-deps] provider pixi needs the system compilers at /usr/bin/cc and /usr/bin/c++ (the provider never lets the child discover a compiler)" >&2
            return 1
        fi
        if ! _ms_pixi_present; then
            echo "[gui-deps] provider pixi needs the pixi binary (bootstrap it first: ./bootstrap.sh)" >&2
            return 1
        fi
        provargs=(-DPROVIDER=pixi -DPIXI_ENV="$pixi_env" -DCOMPILER_C=/usr/bin/cc -DCOMPILER_CXX=/usr/bin/c++)
    elif [ "$provider" = "system" ]; then
        provargs=(-DPROVIDER=system)
    fi
    echo "[gui-deps] profile=$profile provider=$provider config=$bt anchor=$anchor generator=$gen"
    (cd "$ROOT" && "${_MS_STRIP_ENV[@]}" "$(_ms_bridge_env)" \
        cmake -DPROFILE="$profile" -DBUILD_TYPE="$bt" -DWORK_DIR="$anchor/sdl3$ptag" \
              -DGENERATOR="$gen" -DMAKE_PROGRAM="$mk" -DPARALLEL="${MEDIASERVO_GUI_DEPS_PARALLEL:-}" \
              "${provargs[@]}" \
              -P "$ROOT/cmake/gui-deps/build.cmake") || exit $?
}

_ms_build_example() {  # $1=release(0/1); rest = example names (empty = all)
    local release=$1; shift
    # J3: only an EXPLICIT viewer request is a hard failure. The all-targets form
    # (no names) lets CMake skip the GUI examples when the supply is missing.
    local _explicit_viewer=0 _spec
    for _spec in "$@"; do
        case "${_spec#*/}" in framebus_viewer) _explicit_viewer=1 ;; esac
    done
    if [ "$_explicit_viewer" = 1 ]; then
        _ms_viewer_gate || exit 1
    fi
    local profile=debug; [ "$release" = 1 ] && profile=release
    local _cargo_base; _cargo_base=$(_ms_cargo_target_base)
    local _sdk_dir="$_cargo_base/debug"   # build-c always stages debug cdylibs (pixi.toml)
    # build-c prelude (PLAN G7; auto-added when missing — freshness is cargo's job)
    if [ ! -f "$_sdk_dir/libmediaservo_client.so" ]; then
        echo "[example] libmediaservo_client.so missing → running build-c first" >&2
        (cd "$ROOT" && "${PIXI_BIN:-pixi}" run build-c) || exit $?
    fi
    # GUI dependency prelude (sr8 P3, J1): the SDL3 install prefix is an explicit-verb
    # artifact and configure never builds (H2). Auto-run the verb only when the box
    # can satisfy the supply (X11 dev headers); otherwise the examples configure skips
    # the GUI band and the console tools still build (J3).
    local _gdbt=Debug; [ "$release" = 1 ] && _gdbt=Release
    _ms_gui_resolve_supply "${_MS_GUI_SUPPLY_CLI:-}"
    local _gdprov=$_MS_GUI_PROVIDER _gdptag=""
    [ "$_gdprov" != none ] && _gdptag="-$_gdprov"
    local _gdanchor="${MSRTC_BUILD_ROOT:-$ROOT/build}/3rdparty"
    if [ "$_MS_GUI_SUPPLY" != none ] &&
        [ ! -f "$_gdanchor/sdl3$_gdptag/sdl3/install-$_gdbt/lib/cmake/SDL3/SDL3Config.cmake" ]; then
        echo "[example] SDL3 install prefix missing → running build gui-deps (provider=$_gdprov) first" >&2
        _ms_build_gui_deps "$release" "$_gdprov" || exit $?
    fi
    local n spec split b
    local _enames=() _rsnames=()
    if [ $# -gt 0 ]; then
        for spec in "$@"; do
            split=$(_ms_example_split "$spec") || exit 2
            b=${split%%$'\t'*}; n=${split#*$'\t'}
            if [ "$b" = py ]; then
                echo "[example] py band needs no build (run directly: python3 examples/py/$n.py)" >&2
                continue
            fi
            if [ "$b" = rs ]; then
                _rsnames+=("$n")   # batch ④: cargo track, no cmake roundtrip
                continue
            fi
            if ! _ms_examples_is_lib "$n" > /dev/null; then
                echo "[example] unknown example '$n' (see ./mediaservo.sh list example)" >&2
                exit 2
            fi
            # J3: the other GUI example has the same supply requirement as the viewer;
            # an explicit request fails with the install hint instead of a raw make error.
            if [ "$_MS_GUI_SUPPLY" = none ]; then
                case "$n" in imgui_viewer) _ms_viewer_x11_hint; exit 1 ;; esac
            fi
            _enames+=("$n")
        done
    fi
    if [ ${#_rsnames[@]} -gt 0 ]; then
        local rargs=(); for n in "${_rsnames[@]}"; do rargs+=(--example "$n"); done
        echo "\$ cargo build -p examples ${rargs[*]}  (cwd: $ROOT)"
        (cd "$ROOT" && cargo build -p examples "${rargs[@]}") || exit $?
    fi
    # names given but nothing buildable (all py/rs) → no accidental cxx full build
    if [ $# -gt 0 ] && [ ${#_enames[@]} -eq 0 ]; then
        [ ${#_rsnames[@]} -eq 0 ] && echo "[example] no buildable cxx names in arguments (py runs directly, rs builds via cargo track)"
        return 0
    fi
    local gen=Debug; [ "$release" = 1 ] && gen=Release
    # main-tree bridge (batch ① design fact): the link faces mediaservo::<sdk> are
    # registered by the bindings lanes at the repo root — configuring the band alone
    # cannot resolve them anymore. Artifacts land at the same target/examples/bin.
    # The scrubbed PATH drops cargo (F25), so the supplier's official injection pair
    # points discovery at the pixi toolchain — executables only, PATH stays clean.
    local rustinj=()
    if [ -x "$ROOT/.pixi/envs/default/bin/cargo" ]; then
        rustinj=(-DPolyOrch_RUST_CARGO_EXECUTABLE="$ROOT/.pixi/envs/default/bin/cargo" -DPolyOrch_RUSTC_EXECUTABLE="$ROOT/.pixi/envs/default/bin/rustc")
    fi
    local cfgargs=(-S "$ROOT" -B "$_MS_EXAMPLES_BUILD" "-DCMAKE_BUILD_TYPE=$gen" "-DMEDIASERVO_BUILD_EXAMPLES=ON" "-DMEDIASERVO_BUILD_BINDINGS=ON" "-DMEDIASERVO_SDK_DIR=$_sdk_dir" "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON" "-DPolyOrch_VSCODE_DEBUG_ALL=ON" "-DMEDIASERVO_GUI_DEPS_PROVIDER=$_gdprov" "-DMEDIASERVO_GUI_DEPS_ANCHOR=$_gdanchor" "${rustinj[@]}")
    # stale island-style cache (different source dir) = wipe, or cmake hard-errors
    if [ -f "$_MS_EXAMPLES_BUILD/CMakeCache.txt" ] && ! grep -q "^CMAKE_HOME_DIRECTORY:INTERNAL=$ROOT$" "$_MS_EXAMPLES_BUILD/CMakeCache.txt"; then
        rm -rf "$_MS_EXAMPLES_BUILD"
    fi
    # no -G: scrubbed PATH may lack ninja (pixi-only bin); cmake picks its
    # platform default (Makefiles on bare Linux) — same auto-adapt e2e-delivery uses.
    # A supply flip (headers installed/removed) or a provider flip must reconfigure: a
    # build dir configured without the GUI band has no viewer target, and a dir pinned
    # to one provider tree must not silently import the other.
    local _want_supply=0; [ "$_MS_GUI_SUPPLY" != none ] && _want_supply=1
    local _got_supply _got_prov _got_sdk
    _got_supply=$(sed -n 's/^MEDIASERVO_GUI_DEPS_AVAILABLE:[A-Z]*=//p' "$_MS_EXAMPLES_BUILD/CMakeCache.txt" 2>/dev/null | head -1)
    _got_prov=$(sed -n 's/^MEDIASERVO_GUI_DEPS_PROVIDER:[A-Z]*=//p' "$_MS_EXAMPLES_BUILD/CMakeCache.txt" 2>/dev/null | head -1)
    _got_sdk=$(sed -n 's/^MEDIASERVO_SDK_DIR:PATH=//p' "$_MS_EXAMPLES_BUILD/CMakeCache.txt" 2>/dev/null | head -1)
    if [ ! -f "$_MS_EXAMPLES_BUILD/CMakeCache.txt" ] || [ "$profile" != debug ] ||
        [ "${_got_supply:-}" != "$_want_supply" ] || [ "${_got_prov:-none}" != "$_gdprov" ] ||
        [ "${_got_sdk:-}" != "$_sdk_dir" ]; then
        echo "\$ cmake ${cfgargs[*]}  (cwd: $ROOT)"
        (cd "$ROOT" && "${_MS_STRIP_ENV[@]}" "$(_ms_bridge_env)" cmake "${cfgargs[@]}") || exit $?
    fi
    local cmd=(cmake --build "$_MS_EXAMPLES_BUILD")
    if [ ${#_enames[@]} -gt 0 ]; then
        # C-D9: user names map to branded targets (dir == name, target = mediaservo-example-<name>)
        local _bn targs=()
        for _bn in "${_enames[@]}"; do
            case "$_bn" in
                # G4: shipped debug tools — target name == shipped binary name (hyphen)
                framebus_viewer|framebus_stats|framebus_top)
                    targs+=("mediaservo-framebus-${_bn#framebus_}") ;;
                *) targs+=("mediaservo-example-${_bn}") ;;
            esac
        done
        cmd+=(--target "${targs[@]}")
    else
        cmd+=(--parallel)
    fi
    echo "\$ ${cmd[*]}  (cwd: $ROOT)"
    (cd "$ROOT" && "${_MS_STRIP_ENV[@]}" "$(_ms_bridge_env)" "${cmd[@]}") || exit $?
    echo "[example] artifacts → target/examples/bin/ (run one directly: LD_LIBRARY_PATH=$_sdk_dir target/examples/bin/mediaservo-example-<name> [args…])"
    # Windowing hint (moved from the retired run example plane, B7; shown only
    # when a runnable cxx artifact was built — rs/py lanes never need a display).
    # Probe + state, never set for the user — display is session semantics.
    if [ ${#_enames[@]} -gt 0 ] && [ -z "${DISPLAY:-}" ] && [ -z "${SDL_VIDEODRIVER:-}" ]; then
        echo "[example] note: no display env vars (neither DISPLAY nor SDL_VIDEODRIVER set) — windowed runs need one of them; local displays show up under /tmp/.X11-unix (if the artifact reports x11 not available = it was built without X11 dev headers; install them and rebuild); headless acceptance: SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=20 (cb/tex dual-count predicate)" >&2
    fi
}

case "${1:-}" in
    build|build-host|build-server)
        # SR6 batch-beta-2: build family bash-owned; bindings/example still forward
        # to python until their own beta-2 commits land (one-leg-one-owner order).
        # build-host/build-server = compat aliases (retired argparse ALIASES).
        case "${2:-}" in
            -h|--help)
                cat <<'BHEOF'
usage: mediaservo build <target> [flags] [NAME...]

targets:
  all        default; the components in the preset tree
  web        frontend only -> out/server/web (fast lane)
  host       native host chain
  server     non-embedded variant + one-step web assembly
  client     native client chain
  bindings   C ABI / C++ SDK artifacts
  example    examples band (cxx|rs|py; names optional; see 'list example')
  gui-deps   explicit SDL3 build/install verb
  image      container image (prod|dev; see 'build image -h')
  (build-host / build-server are compat aliases of host / server)

flags (general):
  --release              Release configuration (default Debug)
  --debug                explicit Debug (default for build/test; accepted for symmetry)

flags (server only):
  --native               bare-metal build (the default path; explicit form)
  --image runtime|dev    DEPRECATED -> 'build image prod|dev' (runtime->prod)

flags (gui-deps only):
  --supply auto|system|pixi               the single supply decision (also accepted by
                                          `build example`): auto = system X11 headers else
                                          the gui-deps pixi env else `supply=none`
  --profile linux-desktop                retired selector: only the desktop profile
                                          exists now (`--profile headless` errors)
  --provider none|system|pixi             dependency provider (pixi OFF by default)
  --pixi-env NAME                         environment for --provider pixi
  --ecosystem vcpkg|conan                 dev-only intake leg: build a library
  --pkg NAME                              inside the tool from a committed recipe
  --generate-ecosystem                    generate the source archive (strict-first:
                                          nothing fetched without this flag); never
                                          combines with --profile/--provider/
                                          --pixi-env (SDL3/imgui stay on source)
BHEOF
                exit 0
                ;;
        esac
        # build image -h routes to the image sub-help (the generic flag parser
        # below would otherwise reject -h as an unrecognized flag).
        if [ "${2:-}" = image ] && { [ "${3:-}" = "-h" ] || [ "${3:-}" = "--help" ]; }; then
            _ms_build_image prod -h; exit $?
        fi
        _ms_orig=("$@")
        case "${_ms_orig[0]}" in
            build-host) set -- build host "${_ms_orig[@]:1}" ;;
            build-server) set -- build server "${_ms_orig[@]:1}" ;;
        esac
        shift
        tgt=""; image=""; native=0; release=0; names=(); seen_tgt=0; gd_profile=""; gd_provider=""; gd_pixi_env=""; gd_supply=""; gd_eco=""; gd_pkg=""; gd_generate=0; bimg_tag=""; bimg_mirror=""; sdk_only=""; sdk_clean=0; sdk_clean_all=0
        while [ $# -gt 0 ]; do
            case "$1" in
                --release) release=1; shift ;;
                --debug) release=0; shift ;;
                --native) native=1; shift ;;
                --only) [ -n "$sdk_only" ] && { echo "build sdk: --only given more than once (rejected)" >&2; exit 2; }; sdk_only="${2:?build --only needs a value}"; shift 2 ;;
                --clean) sdk_clean=1; shift ;;
                --clean-all) sdk_clean_all=1; shift ;;
                --provider) gd_provider="${2:?build --provider needs a value}"
                            case "$gd_provider" in none|system|pixi) ;; *) echo "build: argument --provider: invalid choice: '$gd_provider' (choose from 'none', 'system', 'pixi')" >&2; exit 2 ;; esac
                            shift 2 ;;
                --pixi-env) gd_pixi_env="${2:?build --pixi-env needs a value}"; shift 2 ;;
                --ecosystem) gd_eco="${2:?build --ecosystem needs a value}"
                             case "$gd_eco" in vcpkg|conan) ;; *) echo "build: argument --ecosystem: invalid choice: '$gd_eco' (choose from 'vcpkg', 'conan')" >&2; exit 2 ;; esac
                             shift 2 ;;
                --pkg) gd_pkg="${2:?build --pkg needs a value}"; shift 2 ;;
                --generate-ecosystem) gd_generate=1; shift ;;
                --profile) gd_profile="${2:?build --profile needs a value}"
                           shift 2
                           case "$gd_profile" in
                               linux-desktop) echo "build: --profile linux-desktop is the only value — the flag is a no-op and retires next cycle" >&2 ;;
                               headless|auto) echo "build: --profile $gd_profile is retired (J1): the headless profile is gone; install the X11 dev headers and build the desktop profile" >&2; exit 2 ;;
                               *) echo "build: argument --profile: invalid choice: '$gd_profile' (only linux-desktop remains)" >&2; exit 2 ;;
                           esac ;;
                --supply) gd_supply="${2:?build --supply needs a value}"
                          case "$gd_supply" in auto|system|pixi) ;; *) echo "build: argument --supply: invalid choice: '$gd_supply' (choose from 'auto', 'system', 'pixi')" >&2; exit 2 ;; esac
                          shift 2 ;;
                 --tag) bimg_tag="${2:?build --tag needs a value}"; shift 2 ;;   # build image only
                --mirror) bimg_mirror="${2:?build --mirror needs a value}"; shift 2 ;;   # build image only
                --image) image="${2:?build --image needs a value}"
                         case "$image" in runtime|dev) ;; *) echo "build: argument --image: invalid choice: '$image' (choose from 'runtime', 'dev')" >&2; exit 2 ;; esac
                         shift 2 ;;
                -h|--help) . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null
                           if [ "$tgt" = sdk ]; then echo "usage: mediaservo build sdk [--only LEG] [--clean|--clean-all] [--release]"; echo "  LEG: $SDK_BUILD_LEGS (web pending S2)"; else echo "usage: mediaservo build <target> ... (see 'mediaservo -h')"; fi; exit 0 ;;
                -*) echo "build: unrecognized flag $1" >&2; exit 2 ;;
                *) if [ $seen_tgt = 0 ]; then tgt="$1"; seen_tgt=1; else names+=("$1"); fi; shift ;;
            esac
        done
        tgt="${tgt:-all}"
        case "$tgt" in all|web|host|server|client|bindings|sdk|example|gui-deps|image) ;; *) echo "build: argument target: invalid choice: '$tgt' (choose from 'all', 'web', 'host', 'server', 'client', 'bindings', 'sdk', 'example', 'gui-deps', 'image')" >&2; [ "$tgt" = weaknet ] && echo "build: weaknet is not a submodule build target — 'build weaknet' in the parent shell drives cargo build -p mediaservo-weaknet directly; the app-tree staging leg rides build server" >&2; exit 2 ;; esac
        if { [ -n "$sdk_only" ] || [ "$sdk_clean" = 1 ] || [ "$sdk_clean_all" = 1 ]; } && [ "$tgt" != sdk ]; then echo "build: --only/--clean/--clean-all only apply to 'build sdk' (current target=$tgt)" >&2; exit 2; fi
        if [ -n "$gd_profile" ] && [ "$tgt" != gui-deps ]; then echo "build --profile only supports build gui-deps (current target=$tgt)" >&2; exit 2; fi
        if [ -n "$gd_supply" ] && [ "$tgt" != gui-deps ] && [ "$tgt" != example ]; then echo "build --supply supports build gui-deps and build example (current target=$tgt)" >&2; exit 2; fi
        if [ -n "$gd_supply" ] && [ -n "$gd_provider" ]; then echo "build: --supply and --provider are the same axis (supply=auto|system|pixi vs provider=none|system|pixi) — pass one" >&2; exit 2; fi
        if [ -n "$gd_provider" ] && [ "$tgt" != gui-deps ]; then echo "build --provider only supports build gui-deps (current target=$tgt)" >&2; exit 2; fi
        if [ -n "$gd_pixi_env" ] && [ "$tgt" != gui-deps ]; then echo "build --pixi-env only supports build gui-deps (current target=$tgt)" >&2; exit 2; fi
        if [ -n "$gd_eco" ] && [ "$tgt" != gui-deps ]; then echo "build --ecosystem only supports build gui-deps (current target=$tgt)" >&2; exit 2; fi
        if [ "$gd_generate" = 1 ] && [ -z "$gd_eco" ]; then echo "build --generate-ecosystem only accompanies --ecosystem (without it nothing is generated, so there is nothing to opt into)" >&2; exit 2; fi
        # two axes, never both (r7 H1): --provider/--pixi-env shape the child env
        # of a source build; --ecosystem lets the tool build the library itself.
        # --profile is the desktop-profile axis of the source lane, refused by
        # the ecosystem lane at the face too -- same reason, stated once here.
        if [ -n "$gd_eco" ]; then
            for _gd_axis in "--provider=$gd_provider" "--pixi-env=$gd_pixi_env" "--profile=$gd_profile"; do
                case "$_gd_axis" in *="") continue ;; esac
                echo "build: $_gd_axis is the build-time/source axis and does not combine with --ecosystem (the library builds inside $gd_eco); drop one of the two" >&2; exit 2
            done
        fi
        if [ -n "$image" ] && [ "$tgt" != server ]; then echo "build --image only supports build server (current target=$tgt)" >&2; exit 2; fi
        if { [ -n "$bimg_tag" ] || [ -n "$bimg_mirror" ]; } && [ "$tgt" != image ]; then echo "build --tag/--mirror only support build image (current target=$tgt)" >&2; exit 2; fi
        # B4 deprecation window (R1): build server --image runtime|dev maps to
        # build image prod|dev (runtime→prod). Kept working one cycle; the alias
        # retires with the next CLI face change.
        if [ -n "$image" ]; then
            _face=prod; [ "$image" = dev ] && _face=dev
            echo "WARN: 'build server --image $image' is deprecated — use 'build image $_face' (runtime→prod mapping; alias retires next cycle)" >&2
            _ms_build_image "$_face"; exit $?
        fi
        if [ "$native" = 1 ] && [ "$tgt" != server ]; then echo "build --native only supports build server (current target=$tgt)" >&2; exit 2; fi
        _MS_GUI_SUPPLY_CLI="$gd_supply"
        case "$tgt" in
            sdk)      _ms_build_sdk "$sdk_only" "$sdk_clean" "$sdk_clean_all" "$release"; exit $? ;;
            bindings) _ms_build_bindings "$release"; exit $? ;;
            example)  _ms_build_example "$release" "${names[@]}"; exit $? ;;
            gui-deps) if [ -n "$gd_eco" ]; then _ms_build_eco_deps "$release" "$gd_eco" "$gd_pkg" "$gd_generate"; exit $?; fi
                      # G0: the supply resolver drives the verb. --provider stays the
                      # low-level compatibility entry (it bypasses the probe on purpose).
                      if [ -n "$gd_supply" ] || [ -z "$gd_provider" ]; then
                          _ms_gui_resolve_supply "${gd_supply:-}"
                          if [ "$_MS_GUI_SUPPLY" = none ]; then
                              echo "build gui-deps: no GUI supply — $_MS_GUI_SUPPLY_REASON" >&2
                              echo "  install the X11 dev headers, or: pixi install -e gui-deps (then --supply pixi)" >&2
                              exit 1
                          fi
                          if [ -z "$gd_provider" ]; then
                              [ "$_MS_GUI_PROVIDER" = pixi ] && gd_provider=pixi
                          fi
                      fi
                      _ms_build_gui_deps "$release" "${gd_provider:-none}" "${gd_pixi_env:-gui-deps}"; exit $? ;;
            all)    _ms_build_host; _ms_build_server "" 0 0; _ms_build_client ;;
            host)   _ms_build_host "$release" ;;
            server) _ms_build_server "$image" "$native" "$release" ;;
            image)  _bimg_args=("${names[@]}")
                    [ -n "$bimg_tag" ] && _bimg_args+=(--tag "$bimg_tag")
                    [ -n "$bimg_mirror" ] && _bimg_args+=(--mirror "$bimg_mirror")
                    _ms_build_image "${_bimg_args[@]}"; exit $? ;;
            client) _ms_build_client ;;
            web)    _ms_build_web ;;
        esac
        exit 0
        ;;
    doctor)
        if [ "${2:-}" = "--fix-toolchain" ]; then
            # T6 / adjudication 40=B + 45=B: print the fix, never execute it.
            # Same hint the deploy probe prints, so the two can never disagree.
            if _ms_cxx20_probe; then
                echo "ok: ${MEDIASERVO_DEPLOY_CXX:-/usr/bin/g++} compiles C++20 — host deploys are good"
                exit 0
            fi
            _ms_cxx20_hint
            exit 0   # doctor stays report-only (exit 0 contract; shell_entry.sh depends on it)
        fi
        # toolchain version probe (was _cmd_env_diagnose: which + --version, first line)
        for t in pixi cargo docker node; do
            if [ "$t" = pixi ]; then p="${PIXI_BIN:-pixi}"; else p="$t"; fi
            if out=$("$p" --version 2>&1); then
                printf '%-8s %s\n' "$t" "${out%%$'\n'*}"
            else
                printf '%-8s %s\n' "$t" "MISSING (or timeout)"
            fi
        done
        # C++ toolchain: the host bridge needs C++20 (T6). Report-only here.
        if _ms_cxx20_probe; then
            printf '%-8s %s (C++20 ok)\n' "g++" "$("${MEDIASERVO_DEPLOY_CXX:-/usr/bin/g++}" -dumpversion)"
        else
            printf '%-8s %s\n' "g++" "TOO OLD for C++20 (host deploy will fail; run: ./msrtc.sh doctor --fix-toolchain)"
        fi
        exit 0
        ;;
    list)
        # example roster per band (C-D8). cxx = the G4 dirs (dir == CLI arg; target/
        # artifact carry the mediaservo-example- brand). rs = the examples package's
        # own [[example]] table, sed-read so cargo stays the single source of truth
        # (the CMake band registry mirrors the same names). py = examples/py/*.py.
        case "${2:-}" in
            -h|--help)
                cat <<'LIEOF'
usage: mediaservo list example

Prints the example names per band: cxx (G4 dirs), rs (the examples package's
[[example]] table), py (examples/py/*.py).

How to run:
  cxx  ./mediaservo.sh build example <name>; run target/examples/bin/<name>
  rs   cargo run -p examples --example <name>
  py   python3 examples/py/<name>.py
  tests: ctest --test-dir build/examples -R <name>
LIEOF
                exit 0
                ;;
        esac
        [ "${2:-}" = example ] || { echo "list: usage: list example" >&2; exit 2; }
        ed="$ROOT/examples/cxx"
        names=()
        for cml in "$ed"/*/CMakeLists.txt; do
            [ -f "$cml" ] || continue
            names+=("$(basename "$(dirname "$cml")")")
        done
        echo "cxx band (dir name = CLI arg; target/artifact carry mediaservo-example- brand; [lib] = non-executable):"
        if [ ${#names[@]} -eq 0 ]; then
            echo "  (no examples in examples/cxx yet)" >&2
        else
            for name in "${names[@]}"; do
                if grep -q "add_library(" "$ed/$name/CMakeLists.txt"; then tag="[lib]"
                elif [ -e "$ROOT/target/examples/bin/mediaservo-example-$name" ]; then tag="[built]"
                else tag="[not built]"; fi
                printf '  %-24s %s\n' "$name" "$tag"
            done
        fi
        if [ -f "$ROOT/examples/sdk/cxx/framebus_viewer/CMakeLists.txt" ]; then
            if [ -e "$ROOT/target/examples/bin/mediaservo-framebus-viewer" ]; then tag="[built]"; else tag="[not built]"; fi
            printf '  %-24s %s\n' "framebus_viewer" "$tag (SDK tool; target mediaservo-framebus-viewer)"
        fi
        for _fbt in stats top; do
            [ -f "$ROOT/examples/sdk/cxx/framebus_$_fbt/CMakeLists.txt" ] || continue
            if [ -e "$ROOT/target/examples/bin/mediaservo-framebus-$_fbt" ]; then tag="[built]"; else tag="[not built]"; fi
            printf '  %-24s %s\n' "framebus_$_fbt" "$tag (SDK tool; target mediaservo-framebus-$_fbt)"
        done
        echo "rs band (cargo track — run: cargo run -p examples --example <name>; CMake face: examples/CMakeLists.txt registry)"
        for name in $(sed -n '/^\[\[example\]\]/{n;s/^name *= *"\(.*\)"/\1/p}' "$ROOT/examples/rs/Cargo.toml"); do
            # the CMake face stages into the build tree's isolated .cargo-target; a
            # plain `cargo build -p examples` lands in target/debug/examples
            if [ -e "$_MS_EXAMPLES_BUILD/.cargo-target/debug/examples/$name" ] ||
               [ -e "$ROOT/target/debug/examples/$name" ]; then tag="[built]"
            else tag="[not built]"; fi
            printf '  %-24s %s\n' "$name" "$tag"
        done
        echo "py band (run directly: python3 examples/py/<name>.py — no build step)"
        for f in "$ROOT"/examples/py/*.py; do
            [ -e "$f" ] || continue
            printf '  %-24s %s\n' "$(basename "$f" .py)" "[script]"
        done
        exit 0
        ;;
    # start|stop|restart|run retired with the run plane (B7, adjudication O-3=D+D1):
    # instance commands live at <prefix>/bin/<brand>-server start|stop|restart <prefix>,
    # dev examples live in their own lanes (build example + run the artifact,
    # cargo run -p examples, python3 examples/py/<name>.py). These verbs now
    # fall through to the unknown-verb hint below; read-only probes stay:
    # status server | logs server.
    logs)
        # was _cmd_logs — flags mirror argparse exactly (default target server,
        # --mode/--native/--env mutually exclusive, rc=2 on bad args)
        shift; tgt=server; mode=""; follow=0; seen_mode=0
        while [ $# -gt 0 ]; do
            case "$1" in
                server|host) tgt="$1"; shift ;;
                --mode) [ $seen_mode = 0 ] || { echo "logs: argument --mode: not allowed with the other mode flags" >&2; exit 2; }
                        case "${2:-}" in native|compose) mode="$2";; *) echo "logs: argument --mode: invalid choice '$2' (choose from native, compose)" >&2; exit 2;; esac
                        seen_mode=1; shift 2 ;;
                --native) [ $seen_mode = 0 ] || { echo "logs: argument --native: not allowed with the other mode flags" >&2; exit 2; }
                        mode=native; seen_mode=1; shift ;;
                --env) [ $seen_mode = 0 ] || { echo "logs: argument --env: not allowed with the other mode flags" >&2; exit 2; }
                       case "${2:-}" in prod) mode=compose;; dev) echo "logs: --env dev retired — dev workflow = 'mediaservo dev ssh' / dev container logs" >&2; exit 2;; *) echo "logs: argument --env: invalid choice '$2'" >&2; exit 2;; esac
                       seen_mode=1; shift 2 ;;
                -f|--follow) follow=1; shift ;;
                *) echo "logs: unexpected argument $1" >&2; exit 2 ;;
            esac
        done
        if [ "$tgt" = server ]; then
            mode="${mode:-native}"
            if [ "$mode" = native ]; then
                inst="${MSRTC_OUT_ROOT:-$ROOT/out}/server"
                if [ "$follow" = 1 ]; then
                    real=()
                    for f in "$inst"/run/logs/*.log; do [ -e "$f" ] && real+=("$f"); done
                    if [ ${#real[@]} -eq 0 ]; then echo "logs: no cluster logs under $inst/run/logs — start the instance first" >&2; exit 1; fi
                    echo "\$ tail -f ${real[*]}"; exec tail -f "${real[@]}"
                fi
                exe=""
                # shellcheck disable=SC2010  # sort-then-first-wins contract over deployed bin/ (incl. .exe.bak skips); glob rewrite deferred until live-verifiable
                for c in $(ls "$inst/bin" 2>/dev/null | grep -- '-server$' | sort); do
                    case "$c" in *.exe.bak) ;; *) exe="$inst/bin/$c"; break;; esac
                done
                if [ -z "$exe" ]; then echo "logs: no deployed server instance under <out>/server — deploy first, or --mode compose" >&2; exit 1; fi
                echo "\$ $exe logs"; exec "$exe" logs
            fi
            command -v docker >/dev/null || { echo "Error: missing dependency 'docker' — install docker and start the daemon" >&2; exit 1; }
            cmd=(docker compose -f "$(_msvc_compose_file prod)" logs)
            [ "$follow" = 1 ] && cmd+=(-f)
            cmd+=(server)
            _msvc_run "${cmd[@]}"
            exit $?
        fi
        if [ -f /tmp/mediaservo-host.log ]; then
            t=(tail -n 100); [ "$follow" = 1 ] && t+=(-f); t+=(/tmp/mediaservo-host.log)
            _msvc_run "${t[@]}" || exit $?
        fi
        echo "host log directory: $HOME/.local/share/oxmgr/logs (instance logs: OXMGR_DATA_DIR/run/logs/mediaservo-streamer-*.err.log)" >&2
        exit 0
        ;;
    status)
        # was _cmd_status_runtime + 8 helper fns — health verdict (rc 0 running /
        # 1 not running / 2 bad args or probe undecidable). Native server = the
        # managed binary's own registry view (F31: forward, never re-implement).
        shift; tgt="${1:-}"; [ $# -gt 0 ] && shift
        mode=""; seen_mode=0; env_arg=""
        while [ $# -gt 0 ]; do
            case "$1" in
                --mode) [ $seen_mode = 0 ] || { echo "status: argument --mode: not allowed with the other mode flags" >&2; exit 2; }
                        case "${2:-}" in native|compose) mode="$2";; *) echo "status: argument --mode: invalid choice '$2'" >&2; exit 2;; esac
                        seen_mode=1; shift 2 ;;
                --native) [ $seen_mode = 0 ] || { echo "status: argument --native: not allowed with the other mode flags" >&2; exit 2; }
                        mode=native; seen_mode=1; shift ;;
                --env) [ $seen_mode = 0 ] || { echo "status: argument --env: not allowed with the other mode flags" >&2; exit 2; }
                       case "${2:-}" in prod) env_arg="$2"; mode=compose;; dev) echo "status: --env dev retired — single prod compose stack" >&2; exit 2;; *) echo "status: argument --env: invalid choice '$2'" >&2; exit 2;; esac
                       seen_mode=1; shift 2 ;;
                *) echo "status: unexpected argument $1" >&2; exit 2 ;;
            esac
        done
        if [ -z "$tgt" ] || { [ "$tgt" != server ] && [ "$tgt" != host ]; }; then
            echo "usage: status {server,host} [--mode native|compose] [--env prod]" >&2; exit 2; fi
        if [ "$tgt" = server ] && [ "${mode:-native}" = native ]; then
            inst="${MSRTC_OUT_ROOT:-$ROOT/out}/server"
            exe=""
            # shellcheck disable=SC2010  # sort-then-first-wins contract over deployed bin/ (incl. .exe.bak skips); glob rewrite deferred until live-verifiable
            for c in $(ls "$inst/bin" 2>/dev/null | grep -- '-server$' | sort); do
                case "$c" in *.exe.bak) ;; *) exe="$inst/bin/$c"; break;; esac
            done
            if [ -z "$exe" ]; then echo "server: no deployed instance under <out>/server — deploy first (mediaservo deploy server --prefix <X>), or --mode compose for containers" >&2; exit 1; fi
            exec "$exe" status "$inst"
        fi
        if [ "$tgt" = server ]; then
            env_now="${env_arg:-$(_msvc_detect_env)}"
            echo "server (compose env=$env_now):"
            command -v docker >/dev/null || { echo "Error: missing dependency 'docker' — install docker and start the daemon" >&2; exit 1; }
            _msvc_run docker compose -f "$(_msvc_compose_file "$env_now")" ps
            code=$(curl --noproxy "*" -s -o /dev/null -w "%{http_code}" --max-time 2 http://127.0.0.1:9800/health 2>/dev/null | tr -d '[:space:]')
            if [ "$code" = 200 ]; then echo "  health 9800: 200 OK"; else echo "  health 9800: ${code:-no response}"; fi
            av="${MEDIASERVO_SFU_ANNOUNCED_IP:-}"
            if [ -z "$av" ]; then
                ips=$(_msvc_announced_ips | paste -sd, -)
                if [ -n "$ips" ]; then av="$ips"; echo "MEDIASERVO_SFU_ANNOUNCED_IP auto-detected: $ips"; fi
            fi
            [ -n "$av" ] && echo "  announced: $av"
            if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx mediaservo-server-1 && [ "$(_msvc_detect_env)" = "$env_now" ]; then exit 0; else exit 1; fi
        fi
        # host: dual brand prefixes (ops#1) + bare oxmgr daemon
        echo "host:"
        any=0; probe_failed=0
        for role in agent streamer capturer oxmgr; do
            pids=""
            if [ "$role" = oxmgr ]; then cands=(oxmgr); else cands=("mediaservo-$role" "host-$role"); fi
            for cname in "${cands[@]}"; do
                o=$(pgrep -x "$cname" 2>/dev/null | tr '\n' ' ')
                if [ -n "$o" ]; then pids="${o% }"; break; fi
            done
            if [ -n "$pids" ]; then any=1; echo "  $role: running pid=$pids"; else echo "  $role: not running"; fi
        done
        if out=$(ss -tulnp 2>/dev/null); then
            case "$out" in *":17980 "*) echo "  gateway 17980: listening" ;; *) echo "  gateway 17980: free" ;; esac
        else probe_failed=1; echo "  gateway 17980: undecidable"; fi
        inst="${OXMGR_DATA_DIR:-}"
        if [ -n "$inst" ]; then log_hint="$(dirname "$inst")/run/logs"; else log_hint="${ROOT%/*}/out/host/run/logs"; fi
        echo "  logs: $log_hint/mediaservo-streamer-<stream>.err.log (C38 layer-2: grep subscription/acl denied/OpenH264)"
        if [ $any = 0 ]; then
            echo "  → host not running — manual: target/debug/mediaservo-host init . && token issue --all . && start . (development) or systemctl --user start oxmgr-<brand>-host.service (deployed)" >&2
        fi
        if [ $probe_failed = 1 ]; then exit 2; elif [ $any = 1 ]; then exit 0; else exit 1; fi
        ;;
    help)
        case "${2:-}" in
            sdk) . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null
                 echo "mediaservo sdk — unified SDK delivery tree"
                 echo "  build   sdk [--only LEG] [--clean|--clean-all] [--release]   LEG: $SDK_BUILD_LEGS"
                 echo "  deploy  sdk [--only LEG] [--release]                          (tree location fixed; no --prefix)"
                 echo "  build:deploy sdk [--only LEG] [--clean|--clean-all]"
                 echo "  package sdk [--only LEG] [--dist DIR] [--allow-dirty]        LEG: $SDK_PACKAGE_LEGS"
                 echo "  clean   sdk [--keep N | --all] [--dry-run]"
                 echo "  tree    <SDK_ROOT>/{include,lib,bin,python,node,docs,examples,licenses,manifest.d}"
                 echo "  detail: <verb> sdk -h"
                 exit 0 ;;
            *) echo "usage: mediaservo help <topic>   (topics: sdk)"; exit 0 ;;
        esac ;;
    clean)
        if [ "${2:-}" = sdk ]; then shift 2; _ms_clean_sdk "$@"; exit $?; fi
        # was _cmd_clean + _rm_path/_rm_tree/_native_runtime_dirs + the mode
        # helpers. Destructive legs mirror the python delete-list exactly;
        # docker lines ride _msvc_run so MEDIASERVO_DRY_RUN=1 can prove the
        # command shape without touching live containers.
        shift; tgt=""; mode=""; seen_mode=0; do_all=0
        while [ $# -gt 0 ]; do
            case "$1" in
                all|server|host|client) [ -z "$tgt" ] || { echo "clean: too many arguments" >&2; exit 2; }; tgt="$1"; shift ;;
                --mode) [ $seen_mode = 0 ] || { echo "clean: argument --mode: not allowed with the other mode flags" >&2; exit 2; }
                        case "${2:-}" in native|compose|both) mode="$2";; *) echo "clean: argument --mode: invalid choice '$2'" >&2; exit 2;; esac
                        seen_mode=1; shift 2 ;;
                --native) [ $seen_mode = 0 ] || { echo "clean: argument --native: not allowed with the other mode flags" >&2; exit 2; }
                        mode=native; seen_mode=1; shift ;;
                --env) [ $seen_mode = 0 ] || { echo "clean: argument --env: not allowed with the other mode flags" >&2; exit 2; }
                       case "${2:-}" in prod) mode=compose;; dev) echo "clean: --env dev retired — single prod compose stack" >&2; exit 2;; *) echo "clean: argument --env: invalid choice '$2'" >&2; exit 2;; esac
                       seen_mode=1; shift 2 ;;
                --all) do_all=1; shift ;;
                *) echo "clean: unexpected argument $1" >&2; exit 2 ;;
            esac
        done
        tgt="${tgt:-all}"; mode="${mode:-native}"
        _ms_rm_path() { [ -e "$1" ] || [ -L "$1" ] || return 0; if [ -d "$1" ] && [ ! -L "$1" ]; then rm -rf "$1"; else rm -f "$1"; fi; }
        if [ "$tgt" = all ] || [ "$tgt" = server ]; then
            if [ "$mode" = native ] || [ "$mode" = both ]; then
                if [ -n "${MSRTC_OUT_ROOT:-}" ]; then base="$MSRTC_OUT_ROOT/server"; else base="$ROOT/data"; fi
                mkdir -p "$base/etc" "$base/logs"; logs_d="$base/logs"
                out_server="${MSRTC_OUT_ROOT:-$ROOT/out}/server"
                pid_file="$logs_d/server-native.pid"
                if [ -f "$pid_file" ]; then
                    pid=$(tr -dc '0-9' < "$pid_file" | head -c 12); pid="${pid:--1}"
                    if [ "$pid" -gt 0 ] 2>/dev/null && [ -d "/proc/$pid" ]; then
                        echo "clean server: stopping bare-metal process pid=$pid"
                        kill "$pid" 2>/dev/null || true
                        for _i in 1 2 3 4; do [ -d "/proc/$pid" ] || break; sleep 0.5; done
                        [ -d "/proc/$pid" ] && kill -9 "$pid" 2>/dev/null || true
                    fi
                fi
                for f in "$logs_d/server-native.pid" "$logs_d/server-native.log" \
                         "$out_server/bin/mediaservo-server" "$out_server/bin/mediaservo-weaknet" \
                         "$ROOT/target/debug/mediaservo-weaknet" "$ROOT/target/release/mediaservo-weaknet" \
                         "$out_server/web" "$ROOT/target/debug/mediaservo-server" "$ROOT/target/release/mediaservo-server"; do
                    _ms_rm_path "$f"
                done
                for f in "$out_server"/bin/*-server "$out_server"/bin/*-weaknet; do [ -f "$f" ] && _ms_rm_path "$f"; done
                for f in "$out_server"/*-server; do [ -L "$f" ] && _ms_rm_path "$f"; done
                [ -L "$out_server/server" ] && _ms_rm_path "$out_server/server"
                for d in "$out_server"/run/oxmgr*; do _ms_rm_path "$d"; done
            fi
            if [ "$mode" = compose ] || [ "$mode" = both ]; then
                command -v docker >/dev/null || { echo "Error: missing dependency 'docker' — install docker and start the daemon" >&2; exit 1; }
                cmd=(docker compose -f "$(_msvc_compose_file prod)" down)
                if [ "$do_all" = 1 ]; then cmd+=(-v); echo "Warning: clean --all deletes the PROD named volumes (etc: secrets/accounts + recordings + run/logs — irreversible)"; fi
                _msvc_run "${cmd[@]}"; rc=$?; [ $rc -ne 0 ] && exit $rc
            fi
        fi
        if [ "$tgt" = all ] || [ "$tgt" = host ] || [ "$tgt" = client ]; then
            if [ -e "$ROOT/target" ]; then
                if rm -rf "$ROOT/target" 2>/dev/null; then echo "deleted: $ROOT/target"; else echo "Warning: cannot delete $ROOT/target (contains container-created root files) — run manually: sudo rm -rf $ROOT/target" >&2; fi
            fi
            if [ -n "${CARGO_TARGET_DIR:-}" ]; then
                echo "Note: CARGO_TARGET_DIR=$CARGO_TARGET_DIR (possibly shared by multiple projects)"
                if [ -e "$CARGO_TARGET_DIR" ]; then
                    if rm -rf "$CARGO_TARGET_DIR" 2>/dev/null; then echo "deleted: $CARGO_TARGET_DIR"; else echo "Warning: cannot delete $CARGO_TARGET_DIR (contains container-created root files) — run manually: sudo rm -rf $CARGO_TARGET_DIR" >&2; fi
                fi
            fi
        fi
        if [ "$do_all" = 1 ] && { [ "$tgt" = all ] || [ "$tgt" = server ]; }; then
            _msvc_run docker builder prune -f; exit $?
        fi
        exit 0
        ;;
    config)
        # was _cmd_config (SR6 batch-beta-1) — dev-track template face.
        # show/set are pure shell; validate rides the mediaservo-gates Rust face
        # (serde_yaml; the pyyaml twin retired with the verb — N4 pattern).
        shift; sub="${1:-}"; [ $# -gt 0 ] && shift
        case "$sub" in
            show)
                for rel in crates/mediaservo-host/config/host.conf config/server.docker.yaml; do
                    echo "--- $rel ---"
                    if [ -f "$ROOT/$rel" ]; then
                        cat "$ROOT/$rel"; echo
                    else
                        echo "(missing: $ROOT/$rel)" >&2
                    fi
                done
                exit 0
                ;;
            set)
                key="${1:-}"
                if [ -z "$key" ] || [ $# -lt 2 ]; then
                    echo "Usage: mediaservo config set <key> <value>" >&2; exit 2
                fi
                value="$2"
                if [ "$key" != signaling.psk ]; then
                    echo "config set: currently supports only signaling.psk (got $key)" >&2; exit 2
                fi
                printf 'signaling.psk = %s\n' "$value" > "$ROOT/config/host.conf"
                echo "wrote config/host.conf (dev track — in prod, use exec to edit the in-volume server.yaml)"
                exit 0
                ;;
            validate)
                if ! (cd "$ROOT" && cargo build -q -p mediaservo-gates); then
                    echo "Error: cannot build mediaservo-gates (config-validate face) — cargo available / pixi activated?" >&2
                    exit 1
                fi
                exec "$(_ms_cargo_target_base)/debug/mediaservo-gates" config-validate --root "$ROOT"
                ;;
            *)
                echo "config: expected show|validate|set <key> <value> (got '${sub:-}')" >&2; exit 2
                ;;
        esac
        ;;
    e2e)
        # was _cmd_e2e + _E2E_SUITES (SR6 batch-beta-1). Honesty ledger: the
        # python face has crashed with NameError since c9d4acb (2026-08-27 —
        # ledger residual '_E2E_SUITES NameError'); the suite table is
        # restored from that face's last living shape. 'host' targeted
        # scripts/e2e-install-host.sh then — the file is e2e-deploy-host.sh today.
        # win32 branch dropped (this entry point is the unix shell).
        shift; suite="${1:-}"
        [ -z "$suite" ] && { echo "mediaservo e2e: error: the following arguments are required: suite" >&2; exit 2; }
        [ $# -gt 1 ] && { echo "mediaservo e2e: error: unrecognized arguments: ${*:2}" >&2; exit 2; }
        case "$suite" in
            sfu|push|ui|host|package|brand|bindings|client|smoke) ;;
            *) echo "mediaservo e2e: error: argument suite: invalid choice: '${suite}' (choose from sfu, push, ui, host, package, brand, bindings, client, smoke)" >&2; exit 2 ;;
        esac
        _ms_check cargo "pixi environment not activated?"
        _ms_check docker "the server container requires docker"
        _ms_check bash "e2e scripts require bash"
        case "$suite" in
            sfu)      cmd=(cargo test -p mediaservo-host --test e2e_sfu) ;;
            push)     cmd=(cargo test -p mediaservo-field --test push_e2e) ;;
            ui)       cmd=(bash -c "cd www/apps/admin && npx playwright test e2e") ;;
            host)     cmd=(bash scripts/e2e-deploy-host.sh) ;;
            package)  cmd=(bash scripts/e2e-package.sh) ;;
            brand)    cmd=(bash scripts/e2e-brand.sh) ;;
            bindings) cmd=(bash scripts/e2e-bindings.sh) ;;
            client)   cmd=(bash scripts/e2e-test.sh) ;;
            smoke)    cmd=(bash scripts/e2e-prod-smoke.sh) ;;
        esac
        echo "e2e $suite: ${cmd[*]}"
        _msvc_run "${cmd[@]}"   # MEDIASERVO_DRY_RUN=1 judges the command shape without firing suites
        exit $?
        ;;
    test)
        # bare = workspace tests (was _cmd_test). The `test example` sub-form
        # retired with the run plane (B7): ctest is the native filter surface —
        # ctest --test-dir build/examples -R <name> (run `build example` first).
        if [ $# -gt 1 ]; then
            echo "mediaservo test: error: argument what: invalid choice: '${2}' (unexpected extra argument)" >&2
            exit 2
        fi
        _ms_check cargo "pixi environment not activated?"
        echo "\$ cargo test --workspace --exclude mediaservo-server"
        exec cargo test --workspace --exclude mediaservo-server
        ;;
    package)
        # SR6 batch-beta-2: release-tar driver on bash (CPack legs + pack-legs
        # templates stay cmake-owned; wheel/pip mechanics are build bindings'
        # territory). Flags mirror the retired argparse (--dist/--brand/--release).
        case "${2:-}" in
            -h|--help)
                cat <<'PKEOF'
usage: mediaservo package <host|server|sdk-field|sdk-client|sdk|image> [--dist DIR] [--brand NAME] [--release|--debug]

Builds a release tarball: <dist>/<brand>-<target>-<ver>-<platform>-<arch>.tar.gz
with a versioned top-level directory (bindings = one-cycle alias of sdk-field).
`package image` is the offline site artifact set (image tar + sha256 + compose
+ .env template + runbook; see `package image -h`); it writes the working-set
folder to <out-root>/images/ and the arch-named archive to <out-root>/packages/.
PACKAGING REQUIRES AN RC VERSION: the workspace version in Cargo.toml must be
X.Y.Z-rc.N (lowercase rc, dot-separated N >= 1), its core must not already be
released in CHANGELOG.md, and the version pins + CHANGELOG.md must be committed
first. Formal X.Y.Z or invalid versions are refused.
  --dist DIR     output directory (default <out-root>/packages; `package image`
                 defaults to <out-root>/images/ — the parent release shell injects
                 the workspace out/, a standalone run defaults to this repo's out/;
                 the legacy dist/ retired)
  --brand NAME   package brand (default MEDIASERVO_BRAND, else mediaservo)
  --release      Release configuration (default)
  --debug        Debug configuration (adds -debug to the package name/top-level dir)
Examples:
  ./mediaservo.sh package host --release
  ./mediaservo.sh package sdk-field --release
  ./mediaservo.sh package image --tag 0.2.0-rc.2
Unpack: tar xzf pkg.tar.gz -C <prefix> --strip-components=1
PKEOF
                exit 0
                ;;
        esac
        shift; tgt="${1:-}"; [ $# -gt 0 ] && shift
        # B3.6: `package image` = offline site artifact set (save/load + manifest
        # + compose + .env + runbook), distinct from the release-tarball targets.
        if [ "$tgt" = image ]; then _ms_package_image "$@"; exit $?; fi
        dist=""; brand=""; release=1; pkg_only=""; pkg_dirty=0
        while [ $# -gt 0 ]; do
            case "$1" in
                --dist) dist="${2:?package --dist needs a value}"; shift 2 ;;
                --brand) brand="${2:?package --brand needs a value}"; shift 2 ;;
                --release) release=1; shift ;;
                --debug) release=0; shift ;;
                --only) pkg_only="${2:?package sdk --only needs a value}"; shift 2 ;;
                --allow-dirty) pkg_dirty=1; shift ;;
                -h|--help) . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null
                           if [ "$tgt" = sdk ]; then echo "usage: mediaservo package sdk [--only LEG] [--dist DIR] [--allow-dirty] [--release|--debug]"; echo "  LEG: $SDK_PACKAGE_LEGS (--only c|cxx: deprecated aliases of native)"; echo "  Requires RC workspace version X.Y.Z-rc.N (see 'mediaservo package -h')"; else echo "usage: mediaservo package <target> ... (see 'mediaservo package -h'; packaging requires an RC version X.Y.Z-rc.N)"; fi; exit 0 ;;
                *) if [ "$tgt" = sdk ] && [ "${1#-}" = "$1" ]; then echo "package: unexpected argument $1 (did you mean --only $1? see 'package sdk -h')" >&2; else echo "package: unexpected argument $1" >&2; fi; exit 2 ;;
            esac
        done
        [ -n "$tgt" ] || { echo "mediaservo package: error: the following arguments are required: target" >&2; exit 2; }
        _ms_package "$tgt" "$dist" "$brand" "$release" "$pkg_only" "$pkg_dirty"
        exit 0
        ;;
    deploy)
        # SR6 P2: bindings leg shell-driven (cmake --install route). SR6 batch-beta-1:
        # the host leg joined; server stays python until its own beta commit. The
        # driver only orchestrates — layout = cmake rows, stateful merge = binary
        # init [bF3], never re-implemented here.
        case "${2:-}" in
            -h|--help)
                cat <<'DHEOF'
usage: mediaservo deploy <bindings|host|server|sdk> [--prefix DIR | --only LEG] [--release|--debug]

Installs a built tree with the cmake install rows; the managed binaries
render state -- this driver only orchestrates.
  bindings   C ABI / C++ SDK install (defaults to the assembled source dir)
  host       native host install; --prefix is REQUIRED (no default, keeps
             out/ clean and stateless)
  server     server install (defaults to the assembled source dir)
  sdk        unified SDK tree install (--only native|python|node|web; no --prefix)

flags:
  --prefix DIR   installation prefix
  --release      Release configuration (default)
  --debug        Debug configuration
Brand: env MEDIASERVO_BRAND (the parent release shell injects it).
DHEOF
                exit 0
                ;;
        esac
        case "${2:-}" in
        host)
            shift 2; prefix=""; build_type=Release
            while [ $# -gt 0 ]; do
                case "$1" in
                    --prefix) prefix="${2:?--prefix needs a value}"; shift 2 ;;
                    --release) build_type=Release; shift ;;
                    --debug) build_type=Debug; shift ;;
                    *) echo "deploy host: unexpected argument $1" >&2; exit 2 ;;
                esac
            done
            [ -n "$prefix" ] || { echo "Error: deploy requires --prefix (no default — prevents polluting out/ stateless delivery; vehicles use /opt/mediaservo-host)" >&2; exit 2; }
            bin_dir="$prefix/bin"
            # brand: env (the parent shell injects MEDIASERVO_BRAND) first, falling back to
            # derivation from the installed instance (python _derive_brand parity:
            # first *-agent hit, host-* legacy names skipped; the multi-brand
            # first-match limit is carried knowingly). Explicit default "mediaservo"
            # maps to the legacy host-* layout (empty brand).
            brand_in="${MEDIASERVO_BRAND:-}"
            if [ -z "$brand_in" ]; then
                for p in "$bin_dir"/*-agent; do
                    [ -e "$p" ] || continue
                    bn=$(basename "$p")
                    case "$bn" in host-*) continue ;; esac
                    brand_in=${bn%"-agent"}; break
                done
            fi
            brand=$brand_in; [ "$brand" = mediaservo ] && brand=""
            rust_brand=${brand:-mediaservo}
            case "$prefix" in
                /opt*) [ "$(id -u)" = 0 ] || { echo "Error: /opt deployment needs root (sudo mediaservo.sh deploy host --prefix /opt/mediaservo-host)" >&2; exit 1; } ;;
            esac
            host_cli=${brand:+${brand}-host}; host_cli=${host_cli:-mediaservo-host}
            # B4 (cli-cmake-single-source, user-adjudicated A): the staging body —
            # guard TEARDOWN (triple stop), placement, oxmgr vendor, init
            # (identity/tokens), env.sh, run dirs and the PIT-119 strip — lives in
            # the deploy-host target (host-legs.cmake.in 1:1 port; R10-K-a teardown
            # parity). The fa48b38 keep-on-bash reservation is paid off: the
            # two-phase single-writer was proven under the bindings/server forwards.
            # This shim keeps registration-desk duties only: parse (above), the root
            # gate, brand derivation, explicit BRAND hand-off, receipt (below).
            export MEDIASERVO_BRAND="$rust_brand"   # always-explicit (fa48b38); init env-override parity
            _ms_deploy_via_target host "$build_type" "MEDIASERVO_DEPLOY_PREFIX_HOST=$prefix" \
                || { echo "Error: deploy host target failed (rc=$?)" >&2; exit 1; }
            echo "host deployed to $prefix (${build_type,,})"
            echo "  bin/    $(ls -1 "$bin_dir" | sort | paste -sd, - | sed 's/,/, /g')"
            echo "  etc/    host.yaml + link/{signing.pem,*.token} (generated by host init, kept on reinstall)"
            echo "  run/    logs/"
            echo "  recordings/"
            echo "  identity.json (0600, device identity — write-only, do not delete)"
            echo "Usage: export PATH=$bin_dir:\$PATH && $host_cli doctor $prefix && $host_cli start $prefix"
            exit 0
            ;;
        bindings)
            shift 2; prefix=""; release=Release
            while [ $# -gt 0 ]; do
                case "$1" in
                    --prefix) prefix="${2:?--prefix needs a value}"; shift 2 ;;
                    --release) release=Release; shift ;;
                    --debug) release=Debug; shift ;;
                    *) echo "deploy bindings: unexpected argument $1" >&2; exit 2 ;;
                esac
            done
            # P2d-2 (U5): implementation retired into the cmake deploy target —
            # this shim resolves args and drives the same dedicated-binaryDir
            # choreography the IDE button uses (single implementation, F29/F32).
            src="${MSRTC_OUT_ROOT:-$ROOT/out}/bindings"
            [ -n "$prefix" ] || prefix="$src"
            if [ ! -d "$src/lib" ]; then echo "Error: no assembled artifacts in $src — run build bindings first" >&2; exit 1; fi
            # PIT-286 guard: a stale install manifest written for a different prefix makes
            # cmake's install(DIRECTORY) skip every header (silent stale include/ tree).
            # PIT-286 (corrected): the manifest is write-only; a frozen include/ is an mtime
            # problem. Drop just the manifest file when it points elsewhere (never the build dir).
            _bman="$ROOT/build/presets/bindings/install_manifest.txt"
            if [ -f "$_bman" ] && ! grep -qF "$prefix/include" "$_bman"; then
                echo "  note: install manifest points elsewhere ($_bman) - refreshing (headers re-plan)" >&2
                rm -f "$_bman"
            fi
            # M6: the bindings prefix rides the host-named cmake channel
            # (MEDIASERVO_DEPLOY_PREFIX_HOST) — bindings reuses it by contract
            # (DeployTargets dedicated binaryDir); rename together only.
            _ms_deploy_via_target bindings "$release" "MEDIASERVO_DEPLOY_PREFIX_HOST=$prefix"
            echo "bindings deployed to $prefix (via cmake deploy target)"
            exit 0
            ;;
        server)
            shift 2; prefix=""; build_type=Release
            while [ $# -gt 0 ]; do
                case "$1" in
                    --prefix) prefix="${2:?--prefix needs a value}"; shift 2 ;;
                    --release) build_type=Release; shift ;;  # B5: server joined the DEPLOY_PROFILE channel (U6) — host/bindings twin
                    --debug) build_type=Debug; shift ;;
                    *) echo "deploy server: unexpected argument $1" >&2; exit 2 ;;
                esac
            done
            [ -n "$prefix" ] || { echo "Error: deploy requires --prefix (no default — prevents polluting out/ stateless delivery; convention: /opt/mediaservo-server)" >&2; exit 2; }
            # (no pre-flight: the body's fresh-goods leg builds the goods itself —
            # D266's "deploy does not trigger builds" retired with the fresh-goods
            # body, B4/B5 button-identical)
            # P2d-2 (U5): assembly+placement retired into the deploy-server target
            # (APP_STAGING=build ride included; fresh-first + web move inside)
            _ms_deploy_via_target server "$build_type" "MEDIASERVO_DEPLOY_PREFIX_SERVER=$prefix" \
                || { echo "Error: deploy server target failed (rc=$?)" >&2; exit 1; }
            exit 0
            ;;
        sdk)
            shift 2; sdk_only=""; release=Release
            while [ $# -gt 0 ]; do
                case "$1" in
                    --only) [ -n "$sdk_only" ] && { echo "deploy sdk: --only given more than once (rejected)" >&2; exit 2; }; sdk_only="${2:?deploy sdk --only needs a value}"; shift 2 ;;
                    --release) release=Release; shift ;;
                    --debug) release=Debug; shift ;;
                    --prefix) echo "deploy sdk: --prefix is not supported (tree location is fixed; use MSRTC_OUT_ROOT / MEDIASERVO_SDK_ROOT)" >&2; exit 2 ;;
                    -h|--help) . "$ROOT/scripts/sdk/legs.sh" 2>/dev/null; echo "usage: mediaservo deploy sdk [--only LEG] [--release|--debug]"; echo "  LEG: $SDK_BUILD_LEGS (web pending S2)"; exit 0 ;;
                    *) echo "deploy sdk: unexpected argument $1" >&2; exit 2 ;;
                esac
            done
            _ms_deploy_sdk "$sdk_only" "$release"; exit $?
            ;;
        *)
            echo "deploy: invalid target '${2:-}' (choose from bindings, host, server, sdk)" >&2
            exit 2
            ;;
        esac
        ;;
esac

# build:deploy composite (2026-09-29: verb surface aligned with the parent-repo shell — the submodule shell
# works standalone without returning to the parent repo. Default prefix=<out>/<target> (the _out_root resolution
# lives in the CLI layer — bindings default there; host/server composite forms still pass --prefix out/<target> explicitly for symmetry).
# host/server deploy runtime data is written under out/<target> — same semantics as the parent shell.
# B2 single-source (cli-cmake-single-source adjudication 1=A): the composite is now parent-agnostic —
# OUT_ROOT honors the parent-shell MSRTC_OUT_ROOT injection when colocated, else caller env, else repo out/;
# --brand rides the deploy leg only (the build face has no brand arg — bare pass-through used to make build die
# on the unexpected argument); relative --prefix is anchored to the caller's cwd (parent _abs_path parity, r1-M3);
# missing target now prints usage + exit 2 instead of falling into the unknown-verb echo (r1-M2: verb is known,
# what is missing is the target).
if [ "${1:-}" = "build:deploy" ]; then
    case "${2:-}" in
        -h|--help)
            cat <<'BDEOF'
usage: mediaservo build:deploy <target> [--prefix DIR] [--brand NAME] [--release|--debug] [build-args...]

Builds then deploys in one step. Default profile = Release (--debug for Debug,
--release kept compatible). Default prefix = <out>/<target> (the parent shell
MSRTC_OUT_ROOT wins when injected). --brand rides the deploy leg only;
every other argument passes through to build/deploy.
BDEOF
            exit 0
            ;;
    esac
    if [ $# -lt 2 ]; then
        echo "usage: mediaservo build:deploy <target> [--prefix DIR] [--brand NAME] [--release|--debug] [build-args...]" >&2
        exit 2
    fi
    # build-env-hygiene L2 (D2=A, 2026-11-23): preflight the cmake build tree
    # BEFORE any cmake step — fail-only with paste-ready fixes; a root-owned or
    # foreign-path cache otherwise dies mid-build with a cryptic CMake error.
    # Bypass: MSRTC_BUILD_HYGIENE_SKIP=1. (B2 single-source preserved: the check
    # lives here, not in the parent shell.)
    if [ -x "$ROOT/scripts/preflight-build.sh" ]; then
        "$ROOT/scripts/preflight-build.sh" || exit $?
    fi
    TARGET="$2"
    shift 2
    OUT_ROOT="${MSRTC_OUT_ROOT:-${OUT_ROOT:-$ROOT/out}}"   # parent-shell injection first, caller env next, repo out/ last
    BUILD_FLAGS=(build "$TARGET")
    if [ "$TARGET" = sdk ]; then DEPLOY_FLAGS=(deploy sdk); else DEPLOY_FLAGS=(deploy "$TARGET" --prefix "$OUT_ROOT/$TARGET"); fi   # R25: sdk tree location is fixed, never inject --prefix
    BD_PROFILE=release
    while [ $# -gt 0 ]; do
        case "$1" in
            --prefix)
                case "$2" in
                    /*) DEPLOY_FLAGS+=(--prefix "$2") ;;      # already absolute
                    *)  DEPLOY_FLAGS+=(--prefix "$PWD/$2") ;;  # caller-cwd anchored
                esac
                shift 2 ;;   # explicit override of the default
            --brand) DEPLOY_FLAGS+=(--brand "$2"); shift 2 ;;   # deploy leg only
            --release) BD_PROFILE=release; shift ;;
            --debug) BD_PROFILE=debug; shift ;;
            --clean|--clean-all) BUILD_FLAGS+=("$1"); shift;;   # R29: orchestration pre-step, build side only
            *) BUILD_FLAGS+=("$1"); DEPLOY_FLAGS+=("$1"); shift;;
        esac
    done
    if [ "$BD_PROFILE" = release ]; then
        BUILD_FLAGS+=(--release); DEPLOY_FLAGS+=(--release)
    else
        BUILD_FLAGS+=(--debug); DEPLOY_FLAGS+=(--debug)
    fi
    # build legs are shell-owned too now (SR6 batch-beta-2) — build re-enters
    # this shell, deploy rides the same arms.
    "$ROOT/mediaservo.sh" "${BUILD_FLAGS[@]}" && "$ROOT/mediaservo.sh" "${DEPLOY_FLAGS[@]}"
    exit $?
fi

echo "mediaservo: unknown verb '${1:-}' — ./mediaservo.sh -h lists the surface" >&2
exit 2
