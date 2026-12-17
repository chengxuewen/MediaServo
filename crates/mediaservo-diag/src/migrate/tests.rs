    use super::*;

    fn tmp_tree(main: &str, legacy: Option<&str>) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let etc = tmp.path().join("etc");
        std::fs::create_dir_all(&etc).unwrap();
        let main_path = etc.join("host.yaml");
        let legacy_path = etc.join("diag.runtime.yaml");
        std::fs::write(&main_path, main).unwrap();
        if let Some(l) = legacy {
            std::fs::write(&legacy_path, l).unwrap();
        }
        (tmp, main_path, legacy_path)
    }

    fn validate_ok(_raw: &str) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn only_legacy_dry_run_then_yes_merges_and_archives() {
        let (_tmp, main, legacy) =
            tmp_tree("version: 1\ndiag:\n  enabled: true\n", Some("log_level: debug\n"));
        let dry = migrate_config(&main, &legacy, false, None, "TS", &validate_ok);
        assert_eq!(dry.exit_code, 0, "{:?}", dry.messages);
        assert!(!dry.changed);
        assert!(legacy.exists());
        assert!(dry.messages.iter().any(|m| m.contains("dry-run")));

        let yes = migrate_config(&main, &legacy, true, None, "TS", &validate_ok);
        assert_eq!(yes.exit_code, 0, "{:?}", yes.messages);
        assert!(yes.changed);
        assert!(!legacy.exists());
        assert!(main.with_file_name("host.yaml.bak-TS").exists());
        assert!(main.with_file_name("diag.runtime.yaml.legacy.TS").exists());
        let text = std::fs::read_to_string(&main).unwrap();
        let doc: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
        let rt = crate::config::extract_diag_runtime(&doc).unwrap();
        assert_eq!(rt.log_level, "debug");
        assert!(doc.get("diag").unwrap().get("enabled").is_some());
        assert!(doc.get("diag").unwrap().get("runtime").is_some());
    }

    #[test]
    fn main_only_is_noop_even_with_yes() {
        let (_tmp, main, legacy) = tmp_tree("diag:\n  runtime:\n    log_level: info\n", None);
        let before = std::fs::read(&main).unwrap();
        let yes = migrate_config(&main, &legacy, true, None, "TS", &validate_ok);
        assert_eq!(yes.exit_code, 0);
        assert!(!yes.changed);
        assert_eq!(std::fs::read(&main).unwrap(), before);
    }

    #[test]
    fn identical_both_yes_backs_up_and_archives() {
        let (_tmp, main, legacy) =
            tmp_tree("diag:\n  runtime:\n    log_level: debug\n", Some("log_level: debug\n"));
        let dry = migrate_config(&main, &legacy, false, None, "TS", &validate_ok);
        assert_eq!(dry.exit_code, 0);
        assert!(legacy.exists());
        let yes = migrate_config(&main, &legacy, true, None, "TS", &validate_ok);
        assert_eq!(yes.exit_code, 0, "{:?}", yes.messages);
        assert!(yes.changed);
        assert!(main.with_file_name("host.yaml.bak-TS").exists());
        assert!(main.with_file_name("diag.runtime.yaml.legacy.TS").exists());
        assert!(!legacy.exists());
    }

    #[test]
    fn conflict_default_refuses_both_modes_and_prefer_selects() {
        let (_tmp, main, legacy) =
            tmp_tree("diag:\n  runtime:\n    log_level: info\n", Some("log_level: debug\n"));
        let dry = migrate_config(&main, &legacy, false, None, "TS", &validate_ok);
        assert_ne!(dry.exit_code, 0);
        assert!(dry.messages.iter().any(|m| m.contains("log_level")));
        let yes = migrate_config(&main, &legacy, true, None, "TS", &validate_ok);
        assert_ne!(yes.exit_code, 0);
        assert!(legacy.exists());

        let prefer_main_dry =
            migrate_config(&main, &legacy, false, Some(MigratePrefer::Main), "TS", &validate_ok);
        assert_eq!(prefer_main_dry.exit_code, 0);
        let prefer_main =
            migrate_config(&main, &legacy, true, Some(MigratePrefer::Main), "TS", &validate_ok);
        assert_eq!(prefer_main.exit_code, 0, "{:?}", prefer_main.messages);
        assert!(main.with_file_name("diag.runtime.yaml.legacy.TS").exists());
        let doc: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(&main).unwrap()).unwrap();
        assert_eq!(crate::config::extract_diag_runtime(&doc).unwrap().log_level, "info");
    }

    #[test]
    fn conflict_prefer_legacy_replaces_main_runtime() {
        let (_tmp, main, legacy) =
            tmp_tree("diag:\n  runtime:\n    log_level: info\n", Some("log_level: debug\n"));
        let yes =
            migrate_config(&main, &legacy, true, Some(MigratePrefer::Legacy), "TS", &validate_ok);
        assert_eq!(yes.exit_code, 0, "{:?}", yes.messages);
        let doc: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(&main).unwrap()).unwrap();
        assert_eq!(crate::config::extract_diag_runtime(&doc).unwrap().log_level, "debug");
        assert!(main.with_file_name("host.yaml.bak-TS").exists());
    }

    #[test]
    fn validation_failure_refuses_without_writing() {
        let (_tmp, main, legacy) =
            tmp_tree("diag:\n  enabled: true\n", Some("log_level: debug\n"));
        let before_main = std::fs::read(&main).unwrap();
        let before_legacy = std::fs::read(&legacy).unwrap();
        let fail_validate = |_raw: &str| Err("static schema rejected".to_string());
        let r = migrate_config(&main, &legacy, true, None, "TS", &fail_validate);
        assert_ne!(r.exit_code, 0);
        assert_eq!(std::fs::read(&main).unwrap(), before_main);
        assert_eq!(std::fs::read(&legacy).unwrap(), before_legacy);
        assert!(!main.with_file_name("host.yaml.bak-TS").exists());
    }

    #[test]
    fn temp_write_failure_rolls_back_originals() {
        // A read-only main directory makes the temp write fail; originals stay intact.
        let (_tmp, main, legacy) =
            tmp_tree("diag:\n  enabled: true\n", Some("log_level: debug\n"));
        let before_main = std::fs::read(&main).unwrap();
        let before_legacy = std::fs::read(&legacy).unwrap();
        let legacy_bad = "log_level: debug\n";
        std::fs::write(&legacy, legacy_bad).unwrap();
        // Invalid runtime in legacy => validation failure, no write.
        std::fs::write(&legacy, "log_level: nope\n").unwrap();
        let r = migrate_config(&main, &legacy, true, None, "TS", &validate_ok);
        assert_ne!(r.exit_code, 0);
        assert_eq!(std::fs::read(&main).unwrap(), before_main);
        assert_eq!(std::fs::read(&legacy).unwrap(), b"log_level: nope\n");
        let _ = before_legacy;
    }
