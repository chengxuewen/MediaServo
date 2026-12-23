# MediaServoAppTree.cmake — SR7: out/{host,server} app delivery layout as install rules
#
# Contract: parent-repo docs/plans/polyorch-sr7-app-tree/PLAN.md (F32-C ruling).
#   * One leg one owner: the branded bin placement python's deploy bodies hand-laid
#     is THIS file now (deletion stroke same commit). Stateful steps (stop, init
#     render, identity, oxmgr vendor copy) are NOT placement and stay in the CLI.
#     B3 re-rule (cli-cmake-single-source, adjudication 2=A): the caddy vendor
#     copy and the etc seed (server.yaml template + accounts/devices) ARE
#     placement now — build-face legs in _mediaservo_app_tree_server; the CLI
#     seeding tail is deleted in the same commit. The runtime-data halves stay
#     stateful untouched: first-writer-wins keeps PIT-158/160 (hot-written
#     devices.yaml, PSK-edited server.yaml survive every re-stage).
#   * Route (ruling N2, verified): polyorch_rust_install DOES accept BINARY-kind
#     handles (supplier pass 1 rejects only rlib handles; the planner stages kind
#     bin into bin/ with exec perms) — but it has no per-row RENAME, and the app
#     tree's physical names ARE the brand (D269 brand = physical name). Mediator
#     rows would land upstream names. Landed route: plain install(PROGRAMS ...
#     RENAME ...) rows + consumer install(CODE) reclaim/link legs.
#   * Gate (cache-var, plan §T0): MEDIASERVO_APP_TREE "" | host | server. An empty
#     value registers ZERO rules — every preset/IDE/gates configure stays
#     behavior-neutral and no lane tree can re-lay an app tree (deploy server never
#     touches the SDK bindings tree and vice versa: the install invocation is
#     scoped to the preset tree whose gate matches the verb).
#   * Brand = cache variable (rule 3): the CLI resolves it (env MEDIASERVO_BRAND →
#     installed-instance derivation) and injects -DMEDIASERVO_BRAND; default empty
#     = upstream names, byte-stable. The SDK face stays brand-free (C47) — app
#     trees are the ONLY branded cmake output.
#   * Server rows source the delivery tree (out/server/bin) through the same
#     ordered hunt python used (BLOCKER-1 dual source: upstream name → brand name)
#     so the PIT-191 protection (build stages final names into the live out/ tree)
#     keeps feeding deploy. Weaknet adds the documented target/{release,debug}
#     fallback + absent = WARN-skip polarity [bF4/bF5]. The "target" prefix is
#     mediaservo_cargo_target_base() (D-I2 single source), never spelled here.
#   * f8f85db rule: every install(CODE) leg below is script-mode policy-neutral
#     (list(FIND), never IN_LIST) — install scripts ignore the project's policy
#     floor and must not depend on CMP0057.
#   * Sweep legs are the whitelist-reclaim equivalents (deploy-ops 4): patterns are
#     the names python matched; the keep manifest is embedded at configure time
#     from THIS tree's brand (co-located installs never rely on each other —
#     oxmgr/caddy provably never match the *-server/*-weaknet/-<role> patterns).
#   * Build assembly mode (SR6 batch-5): `build server`/`build web` ride THIS face
#     through MEDIASERVO_APP_STAGING ('' = deploy — every existing deploy byte
#     parity untouched | build | web). build: the bin/weaknet rows source the FRESH
#     target/{profile} artifacts first (a previous build's out/bin copy must never
#     mask a just-compiled binary — PIT-189 family) through swap legs — file(COPY)
#     into a side dir + file(RENAME) onto the landing name, the atomic .new/
#     os.replace semantics python's staging had: install(PROGRAMS) truncates the
#     destination and would ETXTBSY a LIVE cluster's running bin, and deploy may
#     truncate only because it stops the cluster first — build must never stop
#     anything. The web tree moves dist -> <prefix>/web (rmtree+copytree parity).
#     Root entry shortcuts are a deploy landing: NEVER registered in build mode
#     (the delivery tree stays bin/etc/web exactly like python laid it) — unless
#     MEDIASERVO_APP_ENTRY_LINKS=ON opts a build-assembly face into the landing
#     too (the deploy-targets face: assembly + landing in one button).

set(MEDIASERVO_APP_TREE "" CACHE STRING "app delivery layout to describe at install time: '' (none) | host | server")
set(MEDIASERVO_BRAND "" CACHE STRING "product brand for the physical bin names (D269); empty = upstream names byte-stable")
set(MEDIASERVO_SERVER_OUT_DIR "" CACHE PATH "server delivery root (the CLI-resolved <out>/server) — server placement rows source from here")
set(MEDIASERVO_APP_STAGING "" CACHE STRING "server-tree placement mode: '' (deploy: delivery-tree-first PROGRAMS route) | build (fresh target/{profile} bins via swap legs + web move) | web (web placement only — the build web fast lane)")
set(MEDIASERVO_APP_ENTRY_LINKS OFF CACHE BOOL "register the root entry-link legs under build-assembly staging too (the deploy-targets face is assembly + landing in one pass); OFF = build stages bare and deploy lands the links (assembly/delivery separation is the contract, not a legacy echo)")

# The eight host-tree bin names as cargo spells them (the CLI's HOST_BINS mirror —
# D269 names: host-<app> -> <brand>-<app>, mediaservo-host -> <brand>-host).
set(MEDIASERVO_HOST_BINS mediaservo-host host-agent host-streamer host-capturer
    host-recorder host-controller host-emergency host-audio host-diag)

function(mediaservo_setup_app_tree)
    # The web fast lane rides the same gate: staging=web registers ONLY the web
    # placement legs — build web never touches cargo, so the bin hunt's FATAL
    # polarity must not fire (the tree value stays 'server': the web tree IS the
    # server delivery tree).
    if(MEDIASERVO_APP_STAGING STREQUAL "web")
        _mediaservo_app_web_legs()
        return()
    endif()
    if(MEDIASERVO_APP_TREE STREQUAL "server")
        if(NOT MEDIASERVO_SERVER_OUT_DIR)
            message(FATAL_ERROR
                "MEDIASERVO_APP_TREE=server requires -DMEDIASERVO_SERVER_OUT_DIR=<out>/server "
                "(the CLI resolves the delivery root — MSRTC_OUT_ROOT aware, PIT-189 family)")
        endif()
        _mediaservo_app_tree_server()
    elseif(MEDIASERVO_APP_TREE STREQUAL "host")
        _mediaservo_app_tree_host()
    else()
        message(FATAL_ERROR
            "MEDIASERVO_APP_TREE='${MEDIASERVO_APP_TREE}' is not one of ''|host|server")
    endif()
endfunction()

# -- web placement legs (SR6 batch-5, absorbed from python _stage_web_to_out):
#    the vite dist tree moves wholesale — rmtree+copytree parity = a rm -rf leg
#    registered BEFORE the directory copy (install events run in registration
#    order; P1-pack measured fact). Missing dist keeps the python exit-2 error
#    verbatim at configure time (loud, never a silent hollow web/).
function(_mediaservo_app_web_legs)
    set(_dist "${MEDIASERVO_REPO_ROOT}/www/apps/admin/dist")
    if(NOT EXISTS "${_dist}/index.html")
        message(FATAL_ERROR
            "Error: no artifacts in ${_dist} — pnpm build:admin not run or failed")
    endif()
    # voice app disk face (container-build-rework B3.2/P2-C3): staged at
    # web/voice — the caddy /voice route serves it (the non-embedded binary
    # registers no /voice rust-embed route). Loud-missing parity with admin:
    # R8 asserts /voice content, a hollow web/voice would fail by design.
    set(_voice_dist "${MEDIASERVO_REPO_ROOT}/www/apps/voice/dist")
    if(NOT EXISTS "${_voice_dist}/index.html")
        message(FATAL_ERROR
            "Error: no artifacts in ${_voice_dist} — pnpm build:voice not run or failed")
    endif()
    # monitor app disk face (admin-prototype-restyle P3④, D10=B): staged at
    # web/monitor — the caddy /monitor route serves it same-origin (shared JWT).
    # Loud-missing parity with admin/voice, never silently hollow.
    set(_monitor_dist "${MEDIASERVO_REPO_ROOT}/www/apps/monitor/dist")
    if(NOT EXISTS "${_monitor_dist}/index.html")
        message(FATAL_ERROR
            "Error: no artifacts in ${_monitor_dist} — pnpm build:monitor not run or failed")
    endif()
    install(CODE "execute_process(COMMAND \"\${CMAKE_COMMAND}\" -E rm -rf \"\${CMAKE_INSTALL_PREFIX}/web\")")
    install(DIRECTORY "${_dist}/" DESTINATION web USE_SOURCE_PERMISSIONS)
    install(DIRECTORY "${_voice_dist}/" DESTINATION web/voice USE_SOURCE_PERMISSIONS)
    install(DIRECTORY "${_monitor_dist}/" DESTINATION web/monitor USE_SOURCE_PERMISSIONS)
endfunction()

# -- swap-install leg (build mode only): file(COPY) into a side dir (preserves
#    modes like python's copy2) then file(RENAME) onto the landing name — the
#    atomic replace of the retired shutil.copy2 + os.replace pattern. The
#    transient dir self-cleans long before the reclaim leg globs bin/.
#    ponytail: RENAME-over-existing untested on Windows (server builds are the
#    mediasoup-linux domain; the Windows faces stay out of scope).
function(_mediaservo_app_swap_leg src land_name)
    install(CODE "
        file(MAKE_DIRECTORY \"\${CMAKE_INSTALL_PREFIX}/bin\")
        set(_sw \"\${CMAKE_INSTALL_PREFIX}/bin/.swap-${land_name}\")
        execute_process(COMMAND \"\${CMAKE_COMMAND}\" -E rm -rf \"\${_sw}\")
        file(MAKE_DIRECTORY \"\${_sw}\")
        file(COPY [==[${src}]==] DESTINATION \"\${_sw}\")
        get_filename_component(_bn [==[${src}]==] NAME)
        file(RENAME \"\${_sw}/\${_bn}\" \"\${CMAKE_INSTALL_PREFIX}/bin/${land_name}\")
        execute_process(COMMAND \"\${CMAKE_COMMAND}\" -E rm -rf \"\${_sw}\")
        message(STATUS \"  bin/${land_name}: staged via swap install (build assembly)\")
    ")
endfunction()

# -- server tree: bin/{brand}-server + bin/{brand}-weaknet + reclaim + entry links --
function(_mediaservo_app_tree_server)
    set(_exe "${CMAKE_EXECUTABLE_SUFFIX}")
    if(MEDIASERVO_BRAND)
        set(_sname "${MEDIASERVO_BRAND}-server${_exe}")
        set(_wname "${MEDIASERVO_BRAND}-weaknet${_exe}")
        set(_dname "${MEDIASERVO_BRAND}-server-diag${_exe}")
        set(_link_names "${MEDIASERVO_BRAND}-server")
    else()
        set(_sname "mediaservo-server${_exe}")
        set(_wname "mediaservo-weaknet${_exe}")
        set(_dname "mediaservo-server-diag${_exe}")
        set(_link_names "server;mediaservo-server")
    endif()
    # cargo profile for build-mode sourcing (the host tree's same idiom).
    string(TOLOWER "${CMAKE_BUILD_TYPE}" _profile)
    if(NOT _profile)
        set(_profile debug)
    endif()
    # Single-source cargo artifact root (D-I2): the same resolver the lanes face
    # uses, so a relocated target dir is followed here too.
    mediaservo_cargo_target_base(_cargo_base)

    # BLOCKER-1 dual-source hunt (ordered): upstream name (fresh build) -> brand
    # name (already-migrated tree: a second deploy needs no rebuild). Missing in
    # out/ = deploy precondition failure (D266: deploy does not trigger builds) —
    # same message the CLI used to print before its copy loop. Build assembly
    # prepends the just-compiled target/{profile} artifact so it always wins over
    # any previous build's out/bin residue.
    set(_candidates "")
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        list(APPEND _candidates "${_cargo_base}/${_profile}/mediaservo-server${_exe}")
    endif()
    list(APPEND _candidates "${MEDIASERVO_SERVER_OUT_DIR}/bin/mediaservo-server${_exe}")
    if(MEDIASERVO_BRAND)
        list(APPEND _candidates "${MEDIASERVO_SERVER_OUT_DIR}/bin/${_sname}")
    endif()
    set(_src "")
    foreach(_c IN LISTS _candidates)
        if(NOT _src AND EXISTS "${_c}")
            set(_src "${_c}")
        endif()
    endforeach()
    if(NOT _src)
        list(JOIN _candidates " / " _cand_text)
        message(FATAL_ERROR
            "Error: none of ${_cand_text} exists — rerun the deploy button "
            "(its fresh-goods leg rebuilds the server bin into the shared "
            "target/ right before this configure) or run `build server`; a hit "
            "here despite that means the artifact was cleaned between the "
            "goods leg and this configure — D266)")
    endif()
    # In-place assembly (build:deploy server, prefix = the source tree): a
    # same-name landing is a file(INSTALL) no-op (measured on this cmake) — the
    # upstream->brand migration becomes copy + sweep reclaim (final bytes
    # identical; the transient double name is documented in the SR7 commit).
    # Build mode sources from target/ (never a same-name truncation of a live
    # out/bin binary) and lands through the swap leg instead.
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        _mediaservo_app_swap_leg("${_src}" "${_sname}")
    else()
        install(PROGRAMS "${_src}" DESTINATION bin RENAME "${_sname}")
    endif()

    # weaknet dual source + target/ fallback + absent = WARN skip ([bF4 bF5] —
    # never blocks the server main flow; the oxfile conditional-render predicate
    # belongs to Rust init, nailed by M-1 — cmake only settles the data plane).
    # Build mode puts the freshly compiled target/{profile} binary first.
    set(_wcands "")
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        list(APPEND _wcands "${_cargo_base}/${_profile}/mediaservo-weaknet${_exe}")
    endif()
    list(APPEND _wcands "${MEDIASERVO_SERVER_OUT_DIR}/bin/mediaservo-weaknet${_exe}")
    if(MEDIASERVO_BRAND)
        list(APPEND _wcands "${MEDIASERVO_SERVER_OUT_DIR}/bin/${_wname}")
    endif()
    list(APPEND _wcands
        "${_cargo_base}/release/mediaservo-weaknet${_exe}"
        "${_cargo_base}/debug/mediaservo-weaknet${_exe}")
    set(_wsrc "")
    foreach(_c IN LISTS _wcands)
        if(NOT _wsrc AND EXISTS "${_c}")
            set(_wsrc "${_c}")
        endif()
    endforeach()
    if(_wsrc)
        if(MEDIASERVO_APP_STAGING STREQUAL "build")
            _mediaservo_app_swap_leg("${_wsrc}" "${_wname}")
        else()
            install(PROGRAMS "${_wsrc}" DESTINATION bin RENAME "${_wname}")
        endif()
    else()
        message(WARNING
            "weaknet binary absent from all locations (out/server/bin and target/) — "
            "bin/${_wname} is NOT staged this time (does not block deploy; run build server)")
    endif()

    # server-diag binary (Phase S): branded name, target profile first in build mode.
    set(_dcands "")
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        list(APPEND _dcands "${_cargo_base}/${_profile}/server-diag${_exe}")
    endif()
    list(APPEND _dcands "${MEDIASERVO_SERVER_OUT_DIR}/bin/mediaservo-server-diag${_exe}")
    if(MEDIASERVO_BRAND)
        list(APPEND _dcands "${MEDIASERVO_SERVER_OUT_DIR}/bin/${_dname}")
    endif()
    set(_dsrc "")
    foreach(_c IN LISTS _dcands)
        if(NOT _dsrc AND EXISTS "${_c}")
            set(_dsrc "${_c}")
        endif()
    endforeach()
    if(_dsrc)
        if(MEDIASERVO_APP_STAGING STREQUAL "build")
            _mediaservo_app_swap_leg("${_dsrc}" "${_dname}")
        else()
            install(PROGRAMS "${_dsrc}" DESTINATION bin RENAME "${_dname}")
        endif()
    else()
        message(WARNING
            "server-diag binary absent from all locations (out/server/bin and target/) — "
            "bin/${_dname} is NOT staged this time")
    endif()

    # -- B3 build-face legs (absorbed from the CLI _ms_build_server tail, same commit) --
    # caddy vendor copy: PATH (find_program) -> repo pixi tree -> parent pixi tree
    # -> WARN, never blocking — the CLI probe chain mirrored 1:1; install(PROGRAMS)
    # is content-aware (same bytes = "Up-to-date", no redundant copy — the CLI's
    # realpath idempotence parity), and the sweep-keep whitelist already protects
    # bin/caddy from eviction (see the reclaim leg below).
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        set(_caddy_src "")
        find_program(_caddy_prog caddy)
        if(_caddy_prog)
            set(_caddy_src "${_caddy_prog}")
        else()
            foreach(_c "${MEDIASERVO_REPO_ROOT}/.pixi/envs/default/bin/caddy"
                       "${MEDIASERVO_REPO_ROOT}/../.pixi/envs/default/bin/caddy")
                if(EXISTS "${_c}")
                    set(_caddy_src "${_c}")
                    break()
                endif()
            endforeach()
        endif()
        if(_caddy_src)
            install(PROGRAMS "${_caddy_src}" DESTINATION bin)   # lands as bin/caddy (no RENAME)
        else()
            message(WARNING
                "caddy not found (PATH / repo pixi trees) — bin/caddy is NOT staged; "
                "at start it must come from PATH, otherwise web silently degrades")
        endif()

        # etc seed: server.yaml template (server.docker.yaml with the /opt/mediaservo/etc
        # paths relativized — the CLI's sed parity) + accounts/devices verbatim.
        # FIRST-WRITER-WINS via one script-mode CODE leg (install(FILES) cannot express
        # destination-exists; same pattern as the deploy-face etc mirror above, whose
        # "whatever build staged" promise this leg finally fulfills).
        set(_seed_files "")
        set(_seed_dir "${CMAKE_CURRENT_BINARY_DIR}/etcdist")
        file(MAKE_DIRECTORY "${_seed_dir}")
        if(EXISTS "${MEDIASERVO_REPO_ROOT}/config/server.docker.yaml")
            file(READ "${MEDIASERVO_REPO_ROOT}/config/server.docker.yaml" _tpl)
            string(REPLACE "/opt/mediaservo/etc/accounts.yaml" "accounts.yaml" _tpl "${_tpl}")
            string(REPLACE "/opt/mediaservo/etc/devices.yaml" "devices.yaml" _tpl "${_tpl}")
            file(WRITE "${_seed_dir}/server.yaml" "${_tpl}")
            list(APPEND _seed_files "${_seed_dir}/server.yaml")
        endif()
        foreach(_f accounts.yaml devices.yaml)
            if(EXISTS "${MEDIASERVO_REPO_ROOT}/config/${_f}")
                list(APPEND _seed_files "${MEDIASERVO_REPO_ROOT}/config/${_f}")
            endif()
        endforeach()
        if(_seed_files)
            install(CODE "
                file(MAKE_DIRECTORY \"\${CMAKE_INSTALL_PREFIX}/etc\")
                set(_seedSrc [==[${_seed_files}]==])
                foreach(_f IN LISTS _seedSrc)
                    get_filename_component(_n \"\${_f}\" NAME)
                    if(EXISTS \"\${CMAKE_INSTALL_PREFIX}/etc/\${_n}\")
                        continue()
                    endif()
                    file(COPY \"\${_f}\" DESTINATION \"\${CMAKE_INSTALL_PREFIX}/etc\")
                    message(STATUS \"  etc/\${_n}: template seeded (first-writer-wins)\")
                endforeach()
            ")
        endif()
    endif()

    # etc mirror (SR7 T2): the delivery tree's staged configs (server.yaml + the
    # accounts/devices templates — whatever build staged) land into <prefix>/etc
    # FIRST-WRITER-WINS: the PIT-160 contract (ops runtime data — hot-written
    # devices.yaml, PSK-edited server.yaml — survives redeploys; proven as-found,
    # the live out/etc bytes differ from config/ templates, so the source is the
    # delivery tree, never the templates). install(FILES) rows cannot express a
    # destination-exists condition, so this is one script-mode CODE leg over a
    # configure-time glob (freshness rides the always-reconfigure at the call
    # site); file(COPY) preserves modes exactly like python copy2 (664 family).
    file(GLOB _etcFiles LIST_DIRECTORIES FALSE "${MEDIASERVO_SERVER_OUT_DIR}/etc/*")
    set(_etcKeep "")
    foreach(_f IN LISTS _etcFiles)
        if(EXISTS "${_f}" AND NOT IS_DIRECTORY "${_f}")
            list(APPEND _etcKeep "${_f}")
        endif()
    endforeach()
    list(SORT _etcKeep)
    if(_etcKeep)
        install(CODE "
            file(MAKE_DIRECTORY \"\${CMAKE_INSTALL_PREFIX}/etc\")
            set(_etcSrc [==[${_etcKeep}]==])
            foreach(_f IN LISTS _etcSrc)
                get_filename_component(_n \"\${_f}\" NAME)
                if(EXISTS \"\${CMAKE_INSTALL_PREFIX}/etc/\${_n}\")
                    continue()
                endif()
                file(COPY \"\${_f}\" DESTINATION \"\${CMAKE_INSTALL_PREFIX}/etc\")
                message(STATUS \"  etc/\${_n}: template landed\")
            endforeach()
        ")
    endif()

    # bin whitelist reclaim (deploy-ops 4): delete *-server / *-weaknet / the
    # upstream server name that are not in THIS layout's keep manifest. oxmgr and
    # caddy never match the patterns (python predicate mirrored; the keep list is
    # brand-derived, not landed-derived — weaknet absent this run must NOT evict a
    # previously staged weaknet, exactly python's {oxmgr, bin, wnet-name} keep set).
    set(_keep_rx "${_sname}|${_wname}|oxmgr${_exe}|caddy${_exe}")
    install(CODE "
        set(_keepRx [==[${_keep_rx}]==])
        file(GLOB _binFiles \"\${CMAKE_INSTALL_PREFIX}/bin/*\")
        foreach(_f IN LISTS _binFiles)
            if(IS_SYMLINK \"\${_f}\")
                continue()
            endif()
            get_filename_component(_n \"\${_f}\" NAME)
            if(_n MATCHES \"^(\${_keepRx})\$\")
                continue()
            endif()
            if(_n MATCHES \"-server${_exe}$\" OR _n MATCHES \"-weaknet${_exe}$\"
               OR _n STREQUAL \"mediaservo-server${_exe}\")
                message(STATUS \"  cleaning deployment residue: \${_n}\")
                file(REMOVE \"\${_f}\")
            endif()
        endforeach()
    ")

    # root entry shortcuts (MED4 shape): relative symlinks into bin/ keep the
    # prefix relocatable; a filesystem without symlink support falls back to a
    # copy (best effort — a delivery tree without links beats a failed deploy).
    # Old-brand root links pointing into THIS bin/ are
    # reclaimed (touch only symlinks resolving into <prefix>/bin, never dirs).
    # Build assembly NEVER registers these legs: the delivery tree stays
    # bin/etc/web exactly like python's build staged it (deploy adds links) —
    # the entry-links opt-in is the one exception: that caller IS a deploy
    # (assembly + landing in one button), so its legs land too.
    if(NOT MEDIASERVO_APP_STAGING STREQUAL "build" OR MEDIASERVO_APP_ENTRY_LINKS)
    install(CODE "
        set(_ln [==[${_link_names}]==])
        foreach(_n IN LISTS _ln)
            set(_l \"\${CMAKE_INSTALL_PREFIX}/\${_n}\")
            if(EXISTS \"\${_l}\" OR IS_SYMLINK \"\${_l}\")
                file(REMOVE \"\${_l}\")
            endif()
            file(CREATE_LINK \"bin/${_sname}\" \"\${_l}\" SYMBOLIC RESULT _r)
            if(NOT _r EQUAL 0)
                file(INSTALL \"\${CMAKE_INSTALL_PREFIX}/bin/${_sname}\"
                     DESTINATION \"\${CMAKE_INSTALL_PREFIX}\" RENAME \"\${_n}\"
                     PERMISSIONS OWNER_READ OWNER_WRITE GROUP_READ WORLD_READ
                                 OWNER_EXECUTE GROUP_EXECUTE WORLD_EXECUTE)
            endif()
        endforeach()
        file(GLOB _rootLinks \"\${CMAKE_INSTALL_PREFIX}/*-server\")
        foreach(_l IN LISTS _rootLinks)
            if(NOT IS_SYMLINK \"\${_l}\")
                continue()
            endif()
            get_filename_component(_n \"\${_l}\" NAME)
            list(FIND _ln \"\${_n}\" _ix)
            if(NOT _ix EQUAL -1)
                continue()
            endif()
            # python predicate (prefix / readlink()).resolve().parent == bin_dir —
            # join the RAW link target first (REALPATH on a dangling link returns
            # the link path itself — measured — dead old-brand links would linger).
            file(READ_SYMLINK \"\${_l}\" _raw)
            if(IS_ABSOLUTE \"\${_raw}\")
                set(_joined \"\${_raw}\")
            else()
                get_filename_component(_joined \"\${CMAKE_INSTALL_PREFIX}/\${_raw}\" REALPATH)
            endif()
            get_filename_component(_dir \"\${_joined}\" DIRECTORY)
            get_filename_component(_bin \"\${CMAKE_INSTALL_PREFIX}/bin\" REALPATH)
            if(_dir STREQUAL _bin)
                message(STATUS \"  cleaning old-brand entry link: \${_n}\")
                file(REMOVE \"\${_l}\")
            endif()
        endforeach()
    ")
    endif()

    # build assembly: the web move rides the SAME --install pass (registered after
    # the bin legs; python staged web first — one pass, end state identical).
    if(MEDIASERVO_APP_STAGING STREQUAL "build")
        _mediaservo_app_web_legs()
    endif()
endfunction()

# -- host tree: the 8 branded app bins + reclaim + entry link (SR7 T3) --
# Sources are the cargo workspace target/<profile> (build host is pure compile —
# D266; this is where _assemble_host_binaries read from). Per-name N3 rule: every
# name is cmake-visible (target-dir artifact) -> row, zero ruled-away bins.
# oxmgr (vendor archive layer, plan §5) and env.sh (generated text) STAY python —
# ruled-away markers live at their call sites in mediaservo_cli.py.
function(_mediaservo_app_tree_host)
    set(_exe "${CMAKE_EXECUTABLE_SUFFIX}")
    string(TOLOWER "${CMAKE_BUILD_TYPE}" _profile)
    if(NOT _profile)
        set(_profile debug)
    endif()
    # Single-source cargo artifact root (D-I2), resolved per configure.
    mediaservo_cargo_target_base(_cargo_base)
    set(_srcdir "${_cargo_base}/${_profile}")
    set(_landed "")
    set(_hostdn "")
    foreach(_b IN LISTS MEDIASERVO_HOST_BINS)
        set(_art "${_srcdir}/${_b}${_exe}")
        # missing-src skip = python's "continue" for unbuilt bins (a partial
        # build deploys the names that exist; keep manifest tracks landings).
        if(NOT EXISTS "${_art}")
            continue()
        endif()
        if(MEDIASERVO_BRAND)
            if(_b STREQUAL "mediaservo-host")
                set(_dn "${MEDIASERVO_BRAND}-host${_exe}")
            else()
                string(SUBSTRING "${_b}" 5 -1 _app)   # strip "host-"
                set(_dn "${MEDIASERVO_BRAND}-${_app}${_exe}")
            endif()
        else()
            set(_dn "${_b}${_exe}")
        endif()
        install(PROGRAMS "${_art}" DESTINATION bin RENAME "${_dn}")
        list(APPEND _landed "${_dn}")
        if(_b STREQUAL "mediaservo-host")
            set(_hostdn "${_dn}")
        endif()
    endforeach()
    if(NOT _landed)
        message(FATAL_ERROR
            "no host binaries found under ${_srcdir} — rerun the deploy button "
            "(its fresh-goods leg rebuilds the full bin set into the shared "
            "target/ right before this configure) or run `build host`; a hit "
            "here despite that means the bins were cleaned between the goods "
            "leg and this configure — D266)")
    endif()

    # -- B2 viewer + tools + runtime (D1/D3/D4, J4/F1) -----------------------
    # D4: host binaries carry the brand; the SDK keeps the fixed public name.
    set(_viewer_src "${MEDIASERVO_REPO_ROOT}/target/examples/bin/mediaservo-framebus-viewer${_exe}")
    set(_viewer_dn "")
    if(EXISTS "${_viewer_src}")
        if(MEDIASERVO_BRAND)
            set(_viewer_dn "${MEDIASERVO_BRAND}-framebus-viewer${_exe}")
        else()
            set(_viewer_dn "mediaservo-framebus-viewer${_exe}")
        endif()
        install(PROGRAMS "${_viewer_src}" DESTINATION bin RENAME "${_viewer_dn}")
        list(APPEND _landed "${_viewer_dn}")
        message(STATUS "  bin/${_viewer_dn}: framebus viewer staged")
    else()
        # J4: no X11 dev headers on the build machine -> no viewer, and no failure.
        # The host runtime does not need it; the console/TUI tools still ship.
        message(WARNING
            "  bin/: framebus viewer skipped (J4) — no ${_viewer_src}; run `build example framebus_viewer` on a box with the X11 dev headers to ship it")
    endif()
    # -- G4 (gui-deps-supply §5.8): T0/T1 debug tools, no GUI runtime deps --------
    foreach(_fbtool stats top)
        set(_fbtool_src "${MEDIASERVO_REPO_ROOT}/target/examples/bin/mediaservo-framebus-${_fbtool}${_exe}")
        if(NOT EXISTS "${_fbtool_src}")
            message(FATAL_ERROR
                "no ${_fbtool_src} — run `build example framebus_${_fbtool}` first (G4); the host tree ships both debug tools")
        endif()
        if(MEDIASERVO_BRAND)
            set(_fbtool_dn "${MEDIASERVO_BRAND}-framebus-${_fbtool}${_exe}")
        else()
            set(_fbtool_dn "mediaservo-framebus-${_fbtool}${_exe}")
        endif()
        install(PROGRAMS "${_fbtool_src}" DESTINATION bin RENAME "${_fbtool_dn}")
        list(APPEND _landed "${_fbtool_dn}")
        message(STATUS "  bin/${_fbtool_dn}: framebus ${_fbtool} staged")
    endforeach()
    # PIT-347: install(PROGRAMS) keeps the build-tree RUNPATH; pin shipped tools to
    # the package lib dir so build-host paths cannot load a stale link lib.
    install(SCRIPT "${MEDIASERVO_REPO_ROOT}/cmake/install-fix-framebus-rpath.cmake")
    # -- D1 runtime cdylib: the FrameBus tools need it, not only the viewer -------
    # F1 (2026-12-01 review): outside the viewer branch on purpose — stats/top carry
    # NEEDED libmediaservo_link.so.0, so "skip the viewer" must never drop the lib.
    file(GLOB _link_libs "${_srcdir}/libmediaservo_link.so*")
    if(_link_libs)
        install(FILES ${_link_libs} DESTINATION lib)
        message(STATUS "  lib/: libmediaservo_link.so* staged (framebus tool runtime)")
    else()
        message(FATAL_ERROR
            "framebus tools landed but ${_srcdir}/libmediaservo_link.so* missing — run build bindings/build-c (D1)")
    endif()
    # -- T5/R2-B: the recorder's av closure (2026-12-09) -----------------------
    # recorder links pixi's FFmpeg; the deployed tree must be self-sufficient
    # (bin/../lib rpath). The closure is COMPUTED at install time via ldd (the
    # plan's iron rule: no hand-written lib list — the 5-lib guess measured
    # 40+ deep). What ldd resolves INTO the pixi env is what we copy; the site
    # carries whatever the build machine's system also provides. Runs in the
    # deploy's own env, so .pixi resolution needs the env's LD_LIBRARY_PATH.
    set(_rec_art "${_srcdir}/host-recorder${_exe}")
    if(EXISTS "${_rec_art}")
        install(CODE "
            set(_rec \"${_rec_art}\")
            set(_env_lib \"${MEDIASERVO_REPO_ROOT}/.pixi/envs/default/lib\")
            if(NOT EXISTS \"\${_env_lib}\")
                message(FATAL_ERROR \"recorder closure: pixi env lib \${_env_lib} not found — cannot compute ldd closure\")
            endif()
            execute_process(
                COMMAND \${CMAKE_COMMAND} -E env \"LD_LIBRARY_PATH=\${_env_lib}\" ldd \"\${_rec}\"
                OUTPUT_VARIABLE _ldd_out RESULT_VARIABLE _ldd_rc ERROR_QUIET)
            if(NOT _ldd_rc EQUAL 0)
                message(FATAL_ERROR \"recorder closure: ldd failed on \${_rec}\")
            endif()
            string(REGEX REPLACE \"\\n\" \";\" _ldd_lines \"\${_ldd_out}\")
            set(_closure \"\")
            # deck 禁用轮 (2026-12-09 D6): two kinds of empty closure must NOT be
            # conflated. A recorder that links no av lib at all (deck edge off) is a
            # normal skip; a recorder that DOES need av but resolved none into the
            # pixi env is the original ldd-posture failure and must stay FATAL.
            set(_saw_av FALSE)
            foreach(_l IN LISTS _ldd_lines)
                # \"<name> => <path> (0x...)\": split on whitespace, take field 3
                # (the resolved path) — regex with parens dies inside install(CODE)
                # string transmission (two rounds of escaping), so no regex.
                separate_arguments(_f UNIX_COMMAND \"\${_l}\")
                list(LENGTH _f _nf)
                if(_nf GREATER_EQUAL 4 AND \"\${_f}\" MATCHES \";=>;\")
                    list(GET _f 0 _name)
                    # two plain prefixes, no parens — same escaping reason as the
                    # field-split note below (a paren regex dies in here).
                    if(_name MATCHES \"^libav\" OR _name MATCHES \"^libsw\")
                        set(_saw_av TRUE)
                    endif()
                    list(GET _f 2 _p)
                    if(NOT IS_ABSOLUTE \"\${_p}\")
                        # relative resolutions are repo-root-relative (ldd cwd = repo)
                        set(_p \"${MEDIASERVO_REPO_ROOT}/\${_p}\")
                    endif()
                    # Both the soname symlink (as ldd resolved it — the loader
                    # searches NEEDED by soname) and its real target must
                    # travel: file(COPY) copies a symlink as a symlink, so the
                    # pair lands together and the relative link resolves in lib/.
                    get_filename_component(_rp \"\${_p}\" REALPATH)
                    # deck 禁用轮 follow-up (2026-12-09): the old pattern lost one
                    # backslash across the install(CODE) string transmission and
                    # landed as a bare dot-escape in cmake_install.cmake, where CMake
                    # flags it as an invalid escape sequence (CMP0010) once per ldd
                    # line - 30 warnings per deploy. A character class needs no
                    # escaping at either layer and matches the same literal dot.
                    if(_rp MATCHES \"/[.]pixi/\")
                        # ABI ceiling follow-up (2026-12-14): LD_LIBRARY_PATH aims at
                        # the pixi env, so ldd resolves SYSTEM libraries (libstdc++,
                        # libglib, libz...) into the env too. Shipping those plants the
                        # build box's toolchain on the site and lets the package RUNPATH
                        # override the system libstdc++ -- the mask that hid the 0.1.5
                        # GLIBCXX failure. Skip anything ldconfig already resolves; only
                        # libs the system lacks (the av set this closure exists for) go.
                        # Substring search on the tab-anchored row (no regex: sonames
                        # carry metacharacters, and this text crosses two escape layers).
                        # ldconfig lives in /usr/sbin, which a sanitized install PATH
                        # does not carry -- resolve it, never call it bare (measured:
                        # a bare call fails to find it and the filter is silently
                        # skipped). NOTE: no double quotes inside this block, not even
                        # in comments -- the whole block is one quoted install(CODE)
                        # string and a stray quote closes it early.
                        find_program(_ldc NAMES ldconfig PATHS /usr/sbin /sbin /usr/bin)
                        if(NOT _ldc)
                            message(FATAL_ERROR \"recorder closure: ldconfig not found -- cannot tell system libs from pixi libs\")
                        endif()
                        execute_process(
                            COMMAND \"\${_ldc}\" -p
                            OUTPUT_VARIABLE _ldc_out ERROR_QUIET RESULT_VARIABLE _ldc_rc)
                        string(ASCII 9 _row)
                        string(CONCAT _row \"\${_row}\${_name} \")
                        string(FIND \"\${_ldc_out}\" \"\${_row}\" _hit)
                        if(_ldc_rc EQUAL 0 AND NOT _hit EQUAL -1)
                            continue()
                        endif()
                        list(APPEND _closure \"\${_p}\" \"\${_rp}\")
                    endif()
                endif()
            endforeach()
            list(REMOVE_DUPLICATES _closure)
            if(NOT _closure)
                if(_saw_av)
                    message(FATAL_ERROR \"recorder closure: av libs appear in the ldd output but none resolved into the pixi env for \${_rec} — ldd posture wrong (LD_LIBRARY_PATH)\")
                endif()
                message(STATUS \"  lib/: no av closure staged (recorder links no av lib — deck ffmpeg edge off)\")
            else()
                file(COPY \${_closure} DESTINATION \"\${CMAKE_INSTALL_PREFIX}/lib\")
                message(STATUS \"  lib/: recorder av closure staged (\${_closure} libs -> \${CMAKE_INSTALL_PREFIX}/lib)\")
            endif()
        ")
    else()
        message(FATAL_ERROR
            "recorder artifact ${_rec_art} missing — the goods face's recorder leg must have built it (T5 gate 1 catches this earlier; landing here means the bins were cleaned between build and install)")
    endif()
    # D3: static SDL3/ImGui licenses travel with the binary; no viewer = no licenses.
    if(_viewer_dn)
        file(GLOB _sdl_licenses "${MEDIASERVO_REPO_ROOT}/build/3rdparty/sdl3*/sdl3/source/LICENSE.txt")
        if(_sdl_licenses)
            list(GET _sdl_licenses 0 _sdl_license)
            install(FILES "${_sdl_license}" DESTINATION licenses RENAME SDL3-LICENSE.txt)
        endif()
        if(EXISTS "${MEDIASERVO_REPO_ROOT}/build/3rdparty/imgui/source/LICENSE.txt")
            install(FILES "${MEDIASERVO_REPO_ROOT}/build/3rdparty/imgui/source/LICENSE.txt"
                    DESTINATION licenses RENAME ImGui-LICENSE.txt)
        endif()
    endif()

    # bin whitelist reclaim (deploy-ops 4 + the client/streamer-compat-chain
    # residue of D269): delete role-suffixed files not landed by THIS layout.
    # Symlinks and directories are never touched (python predicate mirrored).
    # f8f85db rule: list(FIND), not IN_LIST.
    set(_roles agent streamer capturer recorder controller emergency audio legacy host client)
    set(_role_rx "")
    foreach(_r IN LISTS _roles)
        string(APPEND _role_rx "|-${_r}${_exe}")
    endforeach()
    string(SUBSTRING "${_role_rx}" 1 -1 _role_rx)
    install(CODE "
        set(_keep [==[${_landed}]==])
        file(GLOB _binFiles LIST_DIRECTORIES FALSE \"\${CMAKE_INSTALL_PREFIX}/bin/*\")
        foreach(_f IN LISTS _binFiles)
            if(IS_SYMLINK \"\${_f}\" OR IS_DIRECTORY \"\${_f}\")
                continue()
            endif()
            get_filename_component(_n \"\${_f}\" NAME)
            list(FIND _keep \"\${_n}\" _ix)
            if(NOT _ix EQUAL -1)
                continue()
            endif()
            # suffix match (python endswith on dash-role) -- no leading anchor;
            # each alternative already starts with the dash.
            if(_n MATCHES \"(${_role_rx})\$\")
                message(STATUS \"  cleaning deployment residue: \${_n}\")
                file(REMOVE \"\${_f}\")
            endif()
        endforeach()
    ")

    # root entry shortcut (MED4 shape): relative symlink to the real branded CLI
    # (empty brand = the dual upstream shortcuts, never a "-host" leftover).
    # The dangling-link case mirrors python (symlink_to succeeds anyway); the
    # copy fallback only runs where symlinks are unsupported.
    if(MEDIASERVO_BRAND)
        set(_link_names "${MEDIASERVO_BRAND}-host")
    else()
        set(_link_names "host;mediaservo-host")
    endif()
    install(CODE "
        set(_ln [==[${_link_names}]==])
        foreach(_n IN LISTS _ln)
            set(_l \"\${CMAKE_INSTALL_PREFIX}/\${_n}\")
            if(EXISTS \"\${_l}\" OR IS_SYMLINK \"\${_l}\")
                file(REMOVE \"\${_l}\")
            endif()
            file(CREATE_LINK \"bin/${_hostdn}\" \"\${_l}\" SYMBOLIC RESULT _r)
            if(NOT _r EQUAL 0)
                file(INSTALL \"\${CMAKE_INSTALL_PREFIX}/bin/${_hostdn}\"
                     DESTINATION \"\${CMAKE_INSTALL_PREFIX}\" RENAME \"\${_n}\"
                     PERMISSIONS OWNER_READ OWNER_WRITE GROUP_READ WORLD_READ
                                 OWNER_EXECUTE GROUP_EXECUTE WORLD_EXECUTE)
            endif()
        endforeach()
    ")
endfunction()
