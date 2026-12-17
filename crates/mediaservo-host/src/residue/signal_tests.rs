    use super::*;
    use super::signal::{
        PIDFD_FALLBACK_WARN, PidfdError, TerminateOps, terminate_survivor,
    };
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    fn sv(pid: u32, owner: &str) -> SurvivorInfo {
        SurvivorInfo {
            pid,
            first_arg: "/opt/host/bin/msrtc-capturer".to_string(),
            owner: owner.to_string(),
            start_time: 100,
        }
    }

    #[test]
    fn residue_clean_uses_pidfd_when_available() {
        let falls = Cell::new(0);
        let opens = Cell::new(0);
        let closes = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|pid| {
                assert_eq!(pid, 42);
                opens.set(opens.get() + 1);
                Ok(7)
            },
            pidfd_signal: &|fd, sig| {
                assert_eq!(fd, 7);
                assert_eq!(sig, libc::SIGTERM);
                Ok(())
            },
            pidfd_close: &|fd| {
                assert_eq!(fd, 7);
                closes.set(closes.get() + 1);
            },
            fallback_kill: &|_, _| {
                falls.set(falls.get() + 1);
                Ok(())
            },
            identity_matches: &|_| true,
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, false, Duration::from_millis(1), &ops);
        assert!(report.signaled_term && report.exited);
        assert_eq!(opens.get(), 1);
        assert_eq!(closes.get(), 1);
        assert_eq!(falls.get(), 0);
        assert!(report.warnings.is_empty());
    }

    #[test]
    fn residue_clean_falls_back_on_pidfd_unsupported_and_warns() {
        let killed = RefCell::new(Vec::new());
        let closes = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| Err(PidfdError::Unsupported(libc::ENOSYS)),
            pidfd_signal: &|_, _| panic!("no pidfd to signal"),
            pidfd_close: &|_| closes.set(closes.get() + 1),
            fallback_kill: &|pid, sig| {
                killed.borrow_mut().push((pid, sig));
                Ok(())
            },
            identity_matches: &|_| true,
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, false, Duration::from_millis(1), &ops);
        assert!(report.signaled_term && report.exited);
        assert_eq!(*killed.borrow(), vec![(42, libc::SIGTERM)]);
        assert_eq!(closes.get(), 0);
        assert!(
            report.warnings.iter().any(|w| w == PIDFD_FALLBACK_WARN),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn residue_clean_esrch_skips_without_fallback_kill() {
        let falls = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| Err(PidfdError::Esrch),
            pidfd_signal: &|_, _| panic!("no pidfd"),
            pidfd_close: &|_| {},
            fallback_kill: &|_, _| {
                falls.set(falls.get() + 1);
                Ok(())
            },
            identity_matches: &|_| true,
            wait_exit: &|_, _| false,
        };
        let report = terminate_survivor(&sv, false, Duration::from_millis(1), &ops);
        assert_eq!(falls.get(), 0, "ESRCH must not fall back to kill");
        assert!(report.error.is_none());
        assert!(!report.signaled_term);
        assert!(report.exited);
    }

    #[test]
    fn residue_clean_pidfd_other_error_no_fallback_kill() {
        let falls = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| Err(PidfdError::Other(libc::EACCES)),
            pidfd_signal: &|_, _| panic!("no pidfd"),
            pidfd_close: &|_| {},
            fallback_kill: &|_, _| {
                falls.set(falls.get() + 1);
                Ok(())
            },
            identity_matches: &|_| true,
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, false, Duration::from_millis(1), &ops);
        assert_eq!(falls.get(), 0, "other errors must not fall back");
        assert!(report.error.is_some());
    }

    #[test]
    fn residue_clean_force_escalates_after_term_timeout() {
        let signals = RefCell::new(Vec::new());
        let opens = Cell::new(0);
        let closes = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| {
                opens.set(opens.get() + 1);
                Ok(7)
            },
            pidfd_signal: &|fd, sig| {
                signals.borrow_mut().push((fd, sig));
                Ok(())
            },
            pidfd_close: &|_| closes.set(closes.get() + 1),
            fallback_kill: &|_, _| Ok(()),
            identity_matches: &|_| true,
            wait_exit: &|_, _| false,
        };
        let report = terminate_survivor(&sv, true, Duration::from_millis(1), &ops);
        assert_eq!(
            *signals.borrow(),
            vec![(7, libc::SIGTERM), (7, libc::SIGKILL)],
            "TERM and KILL must use the same pidfd"
        );
        assert_eq!(opens.get(), 1, "open pidfd once");
        assert_eq!(closes.get(), 1, "close pidfd once");
        assert!(report.signaled_term && report.signaled_kill);
    }

    #[test]
    fn residue_clean_without_force_does_not_sigkill_after_term_timeout() {
        let signals = RefCell::new(Vec::new());
        let closes = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| Ok(7),
            pidfd_signal: &|fd, sig| {
                signals.borrow_mut().push((fd, sig));
                Ok(())
            },
            pidfd_close: &|_| closes.set(closes.get() + 1),
            fallback_kill: &|_, _| Ok(()),
            identity_matches: &|_| true,
            wait_exit: &|_, _| false,
        };
        let report = terminate_survivor(&sv, false, Duration::from_millis(1), &ops);
        assert_eq!(*signals.borrow(), vec![(7, libc::SIGTERM)]);
        assert_eq!(closes.get(), 1);
        assert!(!report.signaled_kill);
        assert!(!report.exited);
    }

    #[test]
    fn residue_clean_identity_change_skips_signal() {
        let signals = Cell::new(0);
        let opens = Cell::new(0);
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| {
                opens.set(opens.get() + 1);
                Ok(7)
            },
            pidfd_signal: &|_, _| {
                signals.set(signals.get() + 1);
                Ok(())
            },
            pidfd_close: &|_| {},
            fallback_kill: &|_, _| {
                signals.set(signals.get() + 1);
                Ok(())
            },
            identity_matches: &|_| false,
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, true, Duration::from_millis(1), &ops);
        assert_eq!(signals.get(), 0);
        assert_eq!(opens.get(), 0, "pre-signal identity check fails before open");
        assert!(report.skipped_identity_changed);

        // Identity changes between pidfd_open and the first signal: the fd is
        // closed without sending anything.
        let checks = Cell::new(0);
        let signals = Cell::new(0);
        let closes = Cell::new(0);
        let ops = TerminateOps {
            pidfd_open: &|_| {
                opens.set(opens.get() + 1);
                Ok(9)
            },
            pidfd_signal: &|_, _| {
                signals.set(signals.get() + 1);
                Ok(())
            },
            pidfd_close: &|_| closes.set(closes.get() + 1),
            fallback_kill: &|_, _| {
                signals.set(signals.get() + 1);
                Ok(())
            },
            identity_matches: &|_| {
                let n = checks.get();
                checks.set(n + 1);
                n == 0
            },
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, true, Duration::from_millis(1), &ops);
        assert_eq!(signals.get(), 0, "post-open identity change skips signal");
        assert_eq!(closes.get(), 1, "opened pidfd still closed");
        assert!(report.skipped_identity_changed);
    }

    #[test]
    fn residue_clean_permission_denied_reports_error_without_escalation() {
        let signals = RefCell::new(Vec::new());
        let sv = sv(42, "/opt/host/run/oxmgr");
        let ops = TerminateOps {
            pidfd_open: &|_| Err(PidfdError::Unsupported(libc::EPERM)),
            pidfd_signal: &|_, _| panic!("no pidfd"),
            pidfd_close: &|_| {},
            fallback_kill: &|_, sig| {
                signals.borrow_mut().push(sig);
                Err(libc::EPERM)
            },
            identity_matches: &|_| true,
            wait_exit: &|_, _| true,
        };
        let report = terminate_survivor(&sv, true, Duration::from_millis(1), &ops);
        assert!(report.error.as_deref().is_some_and(|e| e.contains("EPERM")), "{report:?}");
        assert_eq!(*signals.borrow(), vec![libc::SIGTERM], "no KILL escalation after EPERM");
    }
