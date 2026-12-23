//! cdylib soname setup (D241): the real file libmediaservo_deck.so.MAJOR.MINOR.PATCH,
//! soname = libmediaservo_deck.so.<MAJOR>. Linux only (macOS uses default dylib naming).
//!
//! R10 (binding-review-plan-v2): deck-c statically links FFmpeg (built from the ffmpeg-the-third
//! source), and `--exclude-libs,ALL` keeps static-library symbols out of the dynamic symbol table — when a host binary
//! loads deck.so together with another FFmpeg version there are no symbol clashes (this crate's ms_deck_* exports
//! are defined in the cdylib's own object files and are unaffected).

fn main() {
    // Single source: repository-root MEDIASERVO_ABI_SOVERSION (read by CMake too).
    let abi = {
        let p = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
            .join("../../MEDIASERVO_ABI_SOVERSION");
        std::fs::read_to_string(&p)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "1".to_string())
    };
    #[cfg(target_os = "linux")]
    {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libmediaservo_deck.so.{abi}");
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-libs,ALL");
        // doc25 §5 T2+T1 — explicit export whitelist + vendored runtime alongside existing --exclude-libs,ALL (R10).
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
        // E1 empirical: conda gcc's -static-libstdc++ alone is a NO-OP. -Bstatic sandwich binds libstdc++.a.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-Bstatic,-lstdc++,-Bdynamic");
    }
}
