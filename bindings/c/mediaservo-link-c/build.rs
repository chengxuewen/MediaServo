//! cdylib soname setup (D241): the real file libmediaservo_link.so.MAJOR.MINOR.PATCH,
//! soname = libmediaservo_link.so.<MAJOR>. Linux only (macOS uses default dylib naming).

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
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libmediaservo_link.so.{abi}");
        // doc25 §5 T2+T1 — per-so export whitelist + vendored C++/GCC runtime.
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
        // E1 empirical: conda gcc's -static-libstdc++ alone is a NO-OP (undefined operator new).
        // Explicit -Bstatic sandwich binds libstdc++.a (libgcc_s stays dynamic, stock-focal-safe GCC_4.2.0 nodes).
        println!("cargo:rustc-cdylib-link-arg=-Wl,-Bstatic,-lstdc++,-Bdynamic");
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-libs,ALL");
    }
}
