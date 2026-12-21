    use super::*;
    use std::cell::RefCell;

    use super::signal::TerminateReport;

    fn sv(pid: u32, owner: &str) -> SurvivorInfo {
        SurvivorInfo {
            pid,
            first_arg: "/opt/host/bin/msrtc-capturer".to_string(),
            owner: owner.to_string(),
            start_time: 100,
        }
    }

    #[test]
    fn classify_current_when_owner_matches_home() {
        assert_eq!(
            classify_survivor(&sv(1, "/opt/host/run/oxmgr"), "/opt/host/run/oxmgr"),
            SurvivorScope::Current
        );
    }

    #[test]
    fn classify_current_when_owner_and_home_differ_by_trailing_slash_or_dot_segments() {
        assert_eq!(
            classify_survivor(&sv(1, "/opt/host/run/oxmgr/"), "/opt/host/run/./x/../oxmgr"),
            SurvivorScope::Current
        );
        assert_eq!(normalize_owner_path("//opt//host/./run/oxmgr/").unwrap(), "/opt/host/run/oxmgr");
    }

    #[test]
    fn classify_relative_or_root_owner_not_current() {
        assert_eq!(
            classify_survivor(&sv(1, "relative/oxmgr"), "/opt/host/run/oxmgr"),
            SurvivorScope::ForeignOwner("relative/oxmgr".into())
        );
        assert_eq!(
            classify_survivor(&sv(1, "/"), "/opt/host/run/oxmgr"),
            SurvivorScope::ForeignOwner("/".into())
        );
        assert!(normalize_owner_path("relative").is_err());
        assert!(normalize_owner_path("/").is_err());
        assert!(normalize_owner_path("").is_err());
        assert!(normalize_owner_path("/a/../../b").is_err());
    }

    #[test]
    fn classify_home_normalization_failure_not_current() {
        assert_eq!(
            classify_survivor(&sv(1, "/opt/host/run/oxmgr"), "relative-home"),
            SurvivorScope::ForeignOwner("/opt/host/run/oxmgr".into())
        );
    }

    #[test]
    fn classify_foreign_owner_even_with_shared_bin_path() {
        let mut s = sv(1, "/tmp/opencode/old/run/oxmgr");
        s.first_arg = "/home/maxsense/Documents/ms_rtc/out/host/bin/msrtc-capturer".to_string();
        assert_eq!(
            classify_survivor(&s, "/home/maxsense/Documents/ms_rtc/out/host/run/oxmgr"),
            SurvivorScope::ForeignOwner("/tmp/opencode/old/run/oxmgr".into())
        );
    }

    #[test]
    fn classify_unknown_owner_never_current() {
        for owner in ["owner unknown", ""] {
            assert_eq!(
                classify_survivor(&sv(1, owner), "/opt/host/run/oxmgr"),
                SurvivorScope::UnknownOwner
            );
        }
    }

    #[test]
    fn residue_list_splits_current_and_unknown_warning_sections() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(1, home), sv(2, OWNER_UNKNOWN)];
        let lines = format_residue_list(&rows, home, None, OwnerState::Missing);
        let joined = lines.join("\n");
        assert!(joined.contains("CURRENT"), "{joined}");
        assert!(joined.contains("UNKNOWN OWNER WARNING"), "{joined}");
        assert!(joined.contains("not eligible for default clean"), "{joined}");
        assert!(lines.iter().any(|l| l.contains("pid=1") && l.contains("scope=Current")));
        assert!(lines.iter().any(|l| l.contains("pid=2") && l.contains("scope=UnknownOwner")));
    }

    #[test]
    fn residue_list_shows_owner_state_fields() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(1, home)];
        for state in [OwnerState::Missing, OwnerState::Idle, OwnerState::Active, OwnerState::Unknown] {
            let lines = format_residue_list(&rows, home, None, state);
            let joined = lines.join("\n");
            assert!(joined.contains(&format!("owner_state={}", state.as_str())), "{joined}");
        }
    }

    #[test]
    fn residue_list_unknown_owner_warns_and_excluded_from_clean() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(1, OWNER_UNKNOWN)];
        let lines = format_residue_list(&rows, home, None, OwnerState::Missing);
        assert!(lines.join("\n").contains("pid=1"));
        assert!(
            select_targets(&rows, home, None).is_empty(),
            "unknown owner is never a default clean target"
        );
        let result = run_clean_flow(
            CleanFlowInput {
                home,
                scope_owner: None,
                yes: true,
                force: false,
                allow_live_owner: false,
                owner_state: OwnerState::Missing,
                survivors: rows,
            },
            &mut |_| panic!("must not terminate unknown owner"),
            &|| vec![],
        );
        assert_eq!(result.exit_code, 0);
        assert!(result.terminated.is_empty());
    }

    #[test]
    fn residue_list_restricted_environ_reports_unknown_owner() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(9, OWNER_UNKNOWN)];
        let lines = format_residue_list(&rows, home, None, OwnerState::Missing);
        let joined = lines.join("\n");
        assert!(joined.contains("UNKNOWN OWNER WARNING"), "{joined}");
        assert!(joined.contains("pid=9") && joined.contains("owner=owner unknown"), "{joined}");
    }

    #[test]
    fn residue_owner_state_probe_uses_normalized_path() {
        let captured = RefCell::new(String::new());
        let probe = |p: &str| {
            *captured.borrow_mut() = p.to_string();
            OwnerState::Missing
        };
        let state = probe_owner_state_from_arg("/opt/host/./run/../run/oxmgr/", &probe).unwrap();
        assert_eq!(state, OwnerState::Missing);
        assert_eq!(*captured.borrow(), "/opt/host/run/oxmgr");
        assert!(probe_owner_state_from_arg("relative", &probe).is_err());
    }

    #[test]
    fn residue_clean_unknown_owner_not_default_cleaned() {
        // Already asserted in residue_list_unknown_owner_warns_and_excluded_from_clean;
        // keep the explicit named behavior here with a live current control row.
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(1, OWNER_UNKNOWN), sv(2, home)];
        let targets = select_targets(&rows, home, None);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].pid, 2);
    }

    // Mirrors CleanFlowInput's field order for concise assertions.
    #[allow(clippy::too_many_arguments)]
    fn flow(
        home: &str,
        scope_owner: Option<&str>,
        state: OwnerState,
        yes: bool,
        force: bool,
        allow: bool,
        survivors: Vec<SurvivorInfo>,
        term: &mut dyn FnMut(&SurvivorInfo) -> TerminateReport,
    ) -> CleanFlowResult {
        run_clean_flow(
            CleanFlowInput {
                home,
                scope_owner,
                yes,
                force,
                allow_live_owner: allow,
                owner_state: state,
                survivors,
            },
            term,
            &|| vec![],
        )
    }

    fn ok_term(_sv: &SurvivorInfo) -> TerminateReport {
        TerminateReport {
            signaled_term: true,
            exited: true,
            ..Default::default()
        }
    }

    #[test]
    fn residue_clean_without_yes_is_dry_run() {
        let home = "/opt/host/run/oxmgr";
        let mut called = false;
        let result = flow(
            home,
            None,
            OwnerState::Missing,
            false,
            false,
            false,
            vec![sv(1, home)],
            &mut |s| {
                called = true;
                ok_term(s)
            },
        );
        assert_ne!(result.exit_code, 0);
        assert!(!called, "dry-run must not signal");
        assert!(result.messages.join("\n").contains("dry-run"));
    }

    #[test]
    fn residue_clean_no_targets_exits_zero() {
        let home = "/opt/host/run/oxmgr";
        let result = flow(
            home,
            None,
            OwnerState::Missing,
            true,
            false,
            false,
            vec![],
            &mut |_| panic!("no targets"),
        );
        assert_eq!(result.exit_code, 0);
    }

    #[test]
    fn residue_clean_no_targets_active_or_unknown_exits_zero_with_warning() {
        let home = "/opt/host/run/oxmgr";
        for state in [OwnerState::Active, OwnerState::Unknown] {
            let result = flow(
                home,
                None,
                state,
                true,
                false,
                false,
                vec![],
                &mut |_| panic!("no targets"),
            );
            assert_eq!(result.exit_code, 0, "{state:?}: {:?}", result.messages);
            let joined = result.messages.join("\n");
            assert!(joined.contains("WARN"), "{joined}");
            assert!(joined.contains(state.as_str()), "{joined}");
            assert!(joined.contains("no residue targets"), "{joined}");
        }
    }

    #[test]
    fn residue_clean_never_targets_self_pid() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![sv(std::process::id(), home)];
        assert!(select_targets(&rows, home, None).is_empty());
        let result = flow(
            home,
            None,
            OwnerState::Missing,
            true,
            false,
            false,
            rows,
            &mut |_| panic!("self pid must never be a target"),
        );
        assert_eq!(result.exit_code, 0);
    }

    #[test]
    fn residue_clean_owner_missing_or_idle_allowed() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        for state in [OwnerState::Missing, OwnerState::Idle] {
            let result = flow(
                home,
                Some(foreign),
                state,
                true,
                false,
                false,
                vec![sv(1, foreign)],
                &mut ok_term,
            );
            assert_eq!(result.exit_code, 0, "{state:?}: {:?}", result.messages);
            assert_eq!(result.terminated, vec![1]);
        }
    }

    #[test]
    fn residue_clean_owner_active_refused_without_allow_live_owner() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let result = flow(
            home,
            Some(foreign),
            OwnerState::Active,
            true,
            false,
            false,
            vec![sv(1, foreign)],
            &mut |_| panic!("must refuse active owner"),
        );
        assert_ne!(result.exit_code, 0);
        assert!(result.messages.join("\n").contains("refused"));
    }

    #[test]
    fn residue_clean_owner_active_allowed_with_allow_live_owner() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let result = flow(
            home,
            Some(foreign),
            OwnerState::Active,
            true,
            false,
            true,
            vec![sv(1, foreign)],
            &mut ok_term,
        );
        assert_eq!(result.exit_code, 0, "{:?}", result.messages);
        assert!(result.messages.join("\n").contains("WARN"));
    }

    #[test]
    fn residue_clean_owner_probe_unknown_treated_as_active() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let refused = flow(
            home,
            Some(foreign),
            OwnerState::Unknown,
            true,
            false,
            false,
            vec![sv(1, foreign)],
            &mut |_| panic!("unknown must be treated as active"),
        );
        assert_ne!(refused.exit_code, 0);
        let allowed = flow(
            home,
            Some(foreign),
            OwnerState::Unknown,
            true,
            false,
            true,
            vec![sv(1, foreign)],
            &mut ok_term,
        );
        assert_eq!(allowed.exit_code, 0);
    }

    #[test]
    fn residue_clean_current_active_refused_without_allow_live_owner() {
        let home = "/opt/host/run/oxmgr";
        let result = flow(
            home,
            None,
            OwnerState::Active,
            true,
            false,
            false,
            vec![sv(1, home)],
            &mut |_| panic!("must refuse active current instance"),
        );
        assert_ne!(result.exit_code, 0);
        let msg = result.messages.join("\n");
        assert!(msg.contains("refused") && msg.contains("msrtc-host stop"), "{msg}");
    }

    #[test]
    fn residue_clean_current_active_allowed_with_allow_live_owner() {
        let home = "/opt/host/run/oxmgr";
        let result = flow(
            home,
            None,
            OwnerState::Active,
            true,
            false,
            true,
            vec![sv(1, home)],
            &mut ok_term,
        );
        assert_eq!(result.exit_code, 0, "{:?}", result.messages);
        assert!(result.messages.join("\n").contains("WARN"));
    }

    #[test]
    fn residue_clean_current_unknown_state_refused_by_default() {
        let home = "/opt/host/run/oxmgr";
        let result = flow(
            home,
            None,
            OwnerState::Unknown,
            true,
            false,
            false,
            vec![sv(1, home)],
            &mut |_| panic!("unknown current state refused"),
        );
        assert_ne!(result.exit_code, 0);
    }

    #[test]
    fn residue_clean_current_idle_or_missing_allowed() {
        let home = "/opt/host/run/oxmgr";
        for state in [OwnerState::Idle, OwnerState::Missing] {
            let result = flow(
                home,
                None,
                state,
                true,
                false,
                false,
                vec![sv(1, home)],
                &mut ok_term,
            );
            assert_eq!(result.exit_code, 0, "{state:?}: {:?}", result.messages);
        }
    }

    #[test]
    fn residue_clean_allow_live_owner_requires_owner_and_yes() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        // allow flag without --yes: still dry-run, no signal
        let dry = flow(
            home,
            Some(foreign),
            OwnerState::Active,
            false,
            false,
            true,
            vec![sv(1, foreign)],
            &mut |_| panic!("not without --yes"),
        );
        assert_ne!(dry.exit_code, 0);
        assert!(dry.messages.join("\n").contains("--yes"));
        // --yes without allow flag: refused
        let no_allow = flow(
            home,
            Some(foreign),
            OwnerState::Active,
            true,
            false,
            false,
            vec![sv(1, foreign)],
            &mut |_| panic!("not without allow-live-owner"),
        );
        assert_ne!(no_allow.exit_code, 0);
    }

    #[test]
    fn residue_hint_contains_list_and_clean_commands() {
        let hint = residue_hint("msrtc-host", Path::new("/opt/host"));
        assert!(hint.contains("msrtc-host residue list"), "{hint}");
        assert!(hint.contains("msrtc-host residue clean"), "{hint}");
        assert!(hint.contains("--yes"), "{hint}");
        assert!(hint.contains("--all-owners"), "{hint}");
        assert!(hint.contains("--owner <OXMGR_HOME>"), "{hint}");
    }

    #[test]
    fn residue_hint_uses_shell_quoted_dir() {
        let dir = Path::new("/tmp/\u{7eaf} \u{4e2d}\u{6587}/inst'ance");
        let hint = residue_hint("msrtc-host", dir);
        let quoted = path_safe::quote_shell_arg(&dir.to_string_lossy());
        assert!(hint.contains(&quoted), "hint={hint} quoted={quoted}");
        assert!(hint.contains("residue list"), "{hint}");
    }
    #[test]
    fn group_survivors_by_owner_normalizes_and_splits_buckets() {
        let home = "/opt/host/run/oxmgr";
        let rows = vec![
            sv(1, home),
            sv(2, "/tmp/old/run/oxmgr/"),
            sv(3, OWNER_UNKNOWN),
            sv(4, "relative/owner"),
            sv(5, "/tmp/new/run/oxmgr"),
        ];
        let grouped = group_survivors_by_owner(&rows, home);
        assert_eq!(grouped.current.len(), 1);
        assert_eq!(grouped.unknown.len(), 1);
        assert_eq!(grouped.malformed.len(), 1);
        assert_eq!(grouped.malformed[0].pid, 4);
        assert_eq!(grouped.foreign.len(), 2);
        assert_eq!(grouped.foreign[0].0, "/tmp/new/run/oxmgr");
        assert_eq!(grouped.foreign[1].0, "/tmp/old/run/oxmgr");
        assert_eq!(grouped.foreign[1].1[0].pid, 2);
    }
    #[test]
    fn format_all_owners_list_shows_every_owner_and_warnings() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let rows = vec![sv(1, home), sv(2, foreign), sv(3, OWNER_UNKNOWN), sv(4, "relative/x")];
        let lines = format_all_owners_list(&rows, home, &|_| OwnerState::Active);
        let joined = lines.join("\n");
        assert!(joined.contains("CURRENT (owner=/opt/host/run/oxmgr owner_state=Active)"), "{joined}");
        assert!(
            joined.contains("OWNER /tmp/old/run/oxmgr (owner_state=Active, processes=1)"),
            "{joined}"
        );
        assert!(joined.contains("pid=2") && joined.contains("scope=ForeignOwner"), "{joined}");
        assert!(joined.contains("INVALID OWNER WARNING"), "{joined}");
        assert!(joined.contains("UNKNOWN OWNER WARNING"), "{joined}");
    }
    #[test]
    fn all_owners_clean_dry_run_lists_owners_without_signaling() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let mut stop_called = false;
        let mut term_called = false;
        let input = AllOwnersCleanInput {
            home,
            yes: false,
            force: false,
            allow_live_owner: false,
            survivors: vec![sv(1, home), sv(2, foreign), sv(3, OWNER_UNKNOWN)],
        };
        let probe = |owner: &str| {
            if owner == foreign { OwnerState::Missing } else { OwnerState::Active }
        };
        let mut stop = |_: &str| {
            stop_called = true;
            Ok(vec![])
        };
        let mut terminate = |s: &SurvivorInfo| {
            term_called = true;
            ok_term(s)
        };
        let result = run_all_owners_clean_flow(
            input,
            &probe,
            &|_| None,
            &mut stop,
            &mut terminate,
            &|| vec![],
        );
        assert_ne!(result.exit_code, 0);
        assert!(!stop_called && !term_called, "dry-run must not signal or stop");
        let joined = result.messages.join("\n");
        assert!(joined.contains("skipped current owner"), "{joined}");
        assert!(
            joined.contains("owner=/tmp/old/run/oxmgr owner_state=Missing processes=1"),
            "{joined}"
        );
        assert!(joined.contains("pid=2"), "{joined}");
        assert!(joined.contains("no signal sent"), "{joined}");
    }
    #[test]
    fn all_owners_clean_stops_owner_before_terminating_survivors() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let rows = vec![sv(2, foreign)];
        let events = RefCell::new(Vec::<String>::new());
        let scans = RefCell::new(0u32);
        let input = AllOwnersCleanInput {
            home,
            yes: true,
            force: false,
            allow_live_owner: false,
            survivors: rows.clone(),
        };
        let mut stop = |owner: &str| {
            events.borrow_mut().push(format!("stop:{owner}"));
            Ok(vec!["clean: stopped app msrtc-capturer".to_string()])
        };
        let mut terminate = |s: &SurvivorInfo| {
            events.borrow_mut().push(format!("term:{}", s.pid));
            ok_term(s)
        };
        let rescan = || {
            let mut n = scans.borrow_mut();
            let out = if *n == 0 { rows.clone() } else { vec![] };
            *n += 1;
            out
        };
        let result = run_all_owners_clean_flow(
            input,
            &|_| OwnerState::Active,
            &|_| None,
            &mut stop,
            &mut terminate,
            &rescan,
        );
        assert_eq!(result.exit_code, 0, "{:?}", result.messages);
        assert_eq!(result.terminated, vec![2]);
        assert!(result.messages.join("\n").contains("stopped app msrtc-capturer"));
        assert_eq!(
            *events.borrow(),
            vec!["stop:/tmp/old/run/oxmgr".to_string(), "term:2".to_string()]
        );
    }
    #[test]
    fn all_owners_clean_stop_failure_refuses_unless_allow_live_owner() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let rows = vec![sv(2, foreign)];
        let refused_input = AllOwnersCleanInput {
            home,
            yes: true,
            force: false,
            allow_live_owner: false,
            survivors: rows.clone(),
        };
        let mut stop = |_: &str| Err("daemon unreachable".to_string());
        let mut terminate = |_: &SurvivorInfo| panic!("must refuse before terminating");
        let refused = run_all_owners_clean_flow(
            refused_input,
            &|_| OwnerState::Active,
            &|_| None,
            &mut stop,
            &mut terminate,
            &|| vec![],
        );
        assert_ne!(refused.exit_code, 0);
        let refused_msg = refused.messages.join("\n");
        assert!(refused_msg.contains("stop failed") && refused_msg.contains("refused"));
        let allowed_input = AllOwnersCleanInput {
            home,
            yes: true,
            force: false,
            allow_live_owner: true,
            survivors: rows,
        };
        let mut stop = |_: &str| Err("daemon unreachable".to_string());
        let mut terminate = ok_term;
        let allowed = run_all_owners_clean_flow(
            allowed_input,
            &|_| OwnerState::Active,
            &|_| None,
            &mut stop,
            &mut terminate,
            &|| vec![],
        );
        assert_eq!(allowed.exit_code, 0, "{:?}", allowed.messages);
        assert_eq!(allowed.terminated, vec![2]);
        assert!(allowed.messages.join("\n").contains("--allow-live-owner set"));
    }
    #[test]
    fn all_owners_clean_missing_owner_skips_oxmgr_stop() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/cleanhost/run/oxmgr";
        let input = AllOwnersCleanInput {
            home,
            yes: true,
            force: false,
            allow_live_owner: false,
            survivors: vec![sv(7, foreign)],
        };
        let mut stop = |_: &str| panic!("missing owner must not invoke oxmgr");
        let mut terminate = ok_term;
        let result = run_all_owners_clean_flow(
            input,
            &|_| OwnerState::Missing,
            &|_| None,
            &mut stop,
            &mut terminate,
            &|| vec![],
        );
        assert_eq!(result.exit_code, 0, "{:?}", result.messages);
        assert_eq!(result.terminated, vec![7]);
    }
    #[test]
    fn all_owners_clean_dry_run_shows_autostart_unit() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let input = AllOwnersCleanInput {
            home,
            yes: false,
            force: false,
            allow_live_owner: false,
            survivors: vec![sv(2, foreign)],
        };
        let result = run_all_owners_clean_flow(
            input,
            &|_| OwnerState::Active,
            &|owner| (owner == foreign).then(|| "oxmgr-msrtc-old.service".to_string()),
            &mut |_| panic!("dry-run must not stop"),
            &mut |_| panic!("dry-run must not terminate"),
            &|| vec![],
        );
        assert_ne!(result.exit_code, 0);
        let joined = result.messages.join("\n");
        assert!(joined.contains("action=stop-systemd+stop-oxmgr+clean-residue"), "{joined}");
        assert!(joined.contains("autostart=oxmgr-msrtc-old.service"), "{joined}");
    }
    #[test]
    fn all_owners_clean_stopped_owner_with_no_survivors_reports_cleaned() {
        let home = "/opt/host/run/oxmgr";
        let foreign = "/tmp/old/run/oxmgr";
        let input = AllOwnersCleanInput {
            home,
            yes: true,
            force: false,
            allow_live_owner: false,
            survivors: vec![sv(2, foreign)],
        };
        let result = run_all_owners_clean_flow(
            input,
            &|_| OwnerState::Active,
            &|_| Some("oxmgr-test.service".to_string()),
            &mut |_| Ok(vec!["clean: stopped and unregistered systemd autostart".to_string()]),
            &mut |_| panic!("stop already killed everything; no terminate expected"),
            &|| vec![],
        );
        assert_eq!(result.exit_code, 0, "{:?}", result.messages);
        let joined = result.messages.join("\n");
        assert!(joined.contains("cleaned (0 survivor processes remain)"), "{joined}");
        assert!(!joined.contains("no residue targets"), "{joined}");
    }
