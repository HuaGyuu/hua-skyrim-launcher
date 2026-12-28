#[cfg(not(test))]
mod shared {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ENGLISH: AtomicBool = AtomicBool::new(false);

    pub fn set(value: bool) {
        ENGLISH.store(value, Ordering::Relaxed);
    }

    pub fn get() -> bool {
        ENGLISH.load(Ordering::Relaxed)
    }
}

// Tests run in parallel threads, so the unit-test build keeps the selected
// language per thread to keep localization assertions deterministic.
#[cfg(test)]
mod shared {
    use std::cell::Cell;

    thread_local! {
        static ENGLISH: Cell<bool> = const { Cell::new(false) };
    }

    pub fn set(value: bool) {
        ENGLISH.with(|flag| flag.set(value));
    }

    pub fn get() -> bool {
        ENGLISH.with(|flag| flag.get())
    }
}

/// Sets the language used for backend-generated user-facing messages.
/// Returns false for unsupported language tags.
pub fn set_language(language: &str) -> bool {
    match language.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en-gb" => {
            shared::set(true);
            true
        }
        "zh" | "zh-cn" | "zh-hans" | "zh-hans-cn" => {
            shared::set(false);
            true
        }
        _ => false,
    }
}

pub fn is_english() -> bool {
    shared::get()
}

/// Picks the Chinese or English text for the current interface language.
pub fn tr(zh: impl Into<String>, en: impl Into<String>) -> String {
    if is_english() {
        en.into()
    } else {
        zh.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    #[test]
    fn accepts_known_language_tags() {
        let _ = set_language("zh");
        assert!(set_language("en"));
        assert!(set_language("EN-us"));
        assert!(!set_language("fr"));
        let _ = set_language("zh-CN");
        assert!(!is_english());
    }

    fn fake_tes4() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
        out
    }

    fn fake_base(root: &Path) {
        fs::create_dir_all(root.join("Data")).unwrap();
        fs::write(root.join("SkyrimSE.exe"), b"MZ").unwrap();
        fs::write(root.join("skse64_loader.exe"), b"MZ").unwrap();
        fs::write(root.join("Data").join("Skyrim.esm"), fake_tes4()).unwrap();
    }

    /// Gated English-output smoke test: run with
    /// `HSL_TEST_I18N=1 cargo test english_backend_messages_when_requested -- --test-threads=1`.
    /// Without the environment variable it returns immediately so the regular
    /// parallel test run is unaffected (the test build keeps the language per thread).
    #[test]
    fn english_backend_messages_when_requested() {
        if std::env::var("HSL_TEST_I18N").ok().as_deref() != Some("1") {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        fake_base(&base);
        let store = crate::store::Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();

        assert!(set_language("en"));
        assert!(is_english());

        // Registration error in English.
        let missing_dir = temp.path().join("definitely-not-skyrim");
        let registration = store
            .register_base(&missing_dir)
            .expect_err("an invalid base must be rejected")
            .to_string();
        assert!(
            registration.contains("game directory does not exist"),
            "unexpected registration error: {registration}"
        );

        store.register_base(&base).unwrap();
        let detail = store.create_instance("Test Instance", "frost", false).unwrap();
        let id = detail.summary.id.clone();

        // Delete-save / import errors in English.
        let save_error = crate::saves::validate_save_for_delete(Path::new(&detail.paths.root), "bad.txt")
            .expect_err("a non-.ess name must be rejected")
            .to_string();
        assert_eq!(save_error, "Invalid save file name");
        let import_error = store
            .import_saves(&id, &id)
            .expect_err("importing from the same instance must fail")
            .to_string();
        assert!(
            import_error.contains("current instance itself"),
            "unexpected import error: {import_error}"
        );

        // Diagnostics preflight in English: drop the base registration so the
        // "base-missing" issue is produced deterministically.
        fs::remove_file(store.root().join("config.json")).unwrap();
        let preflight = crate::diagnostics::preflight(&store, &id).unwrap();
        let issue = preflight
            .issues
            .iter()
            .find(|issue| issue.id == "base-missing")
            .expect("base-missing issue expected");
        assert_eq!(issue.title, "No shared game base registered");
        assert!(
            issue.suggestion.contains("Register the game base on the settings page"),
            "unexpected suggestion: {}",
            issue.suggestion
        );

        // Error center labels and notes in English.
        fs::write(
            Path::new(&detail.paths.logs).join("launch-20260101-000000.log"),
            "error: boom\n",
        )
        .unwrap();
        let center = crate::diagnostics::error_center(&store, &id).unwrap();
        let launch_log = center
            .logs
            .iter()
            .find(|log| log.key == "launch")
            .expect("launch log should be listed");
        assert!(
            launch_log.label.starts_with("Latest launch log ("),
            "unexpected log label: {}",
            launch_log.label
        );
        assert!(
            center
                .notes
                .iter()
                .any(|note| note.contains("Papyrus logging is disabled")),
            "unexpected notes: {:?}",
            center.notes
        );
        assert!(center
            .findings
            .iter()
            .any(|finding| finding.message.contains("error: boom")));

        // Diagnostic report fields in English.
        let report =
            crate::report::build_error_report(&store, Some(&id), "Launch failed", "missing masters");
        assert!(report.contains("Hua Skyrim Launcher error report"));
        assert!(report.contains("Error title: Launch failed"));
        assert!(report.contains(&format!("Instance: Test Instance ({id})")));
        assert!(report.contains("Mod list (highest to lowest priority):"));
        assert!(report.contains("Missing masters: none"));
        assert!(report.contains("Game base: not registered"));

        // Restore the default Chinese language.
        assert!(set_language("zh"));
        assert!(!is_english());
        assert_eq!(tr("中文", "English"), "中文");
    }
}
