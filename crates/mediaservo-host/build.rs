//! Link-arg patch for the vehicle box (see also PIT-199 family).
//!
//! The `--lib` test artifact pulls in libwebrtc.a's remaining objects wholesale
//! (archive-selected on rlib undefined symbols), including the XDG desktop-portal
//! objects that reference `g_object_unref` / glib. Under `-Wl,--as-needed` the
//! glib/gobject dylibs get dropped because those undefined symbols live inside a
//! static archive the linker does not count as "needed" at dylib-scan time —
//! the test link then dies with "DSO missing from command line".
//!
//! Force-loading glib around the link line is neutral for the binaries (glib was
//! already loaded when present) and unblocks the tests once, here, instead of a
//! per-invocation RUSTFLAGS that would rebuild the whole workspace.
//!
//! T5 (2026-12-09): the rpath below is broadcast to ALL host bins (build.rs is
//! package-shared) — that is harmless by construction: bin/../lib carries the
//! av closure only in the deployed tree; for the 7 bins that never reference
//! av symbols, the empty dir simply never resolves anything. Do not "fix" the
//! broadcast by gating it on a bin name; there is no per-bin face here.
//!
//! deck-disable round (2026-12-09 D3): with deck's ffmpeg edge off, NO host bin references
//! av symbols and the deployed lib/ carries no av closure, so this rpath currently
//! has no service object (measured: all 8 host bins NEEDED 0 own .so + 0 pixi libs).
//! It is kept on purpose — the deck-ffmpeg session restores the recorder edge and the
//! rpath becomes load-bearing again, so dropping it here would mean redoing R2-B.
//! Nothing to fix while it resolves nothing.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // recorder site self-sufficiency (R2-B): resolve av dylibs from the
    // deployed lib/ next to bin/ ($ORIGIN/../lib), not from the build machine.
    // (deck-disable round: no av edge on the host face today — see the module note above.)
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib");
    // Gate to the Jetson-family aarch64 box ONLY, and only when the system glib
    // dev symlink exists: on x86_64 (link-healthy dev boxes, future CI runners)
    // libglib2.0-dev may be absent and -lglib-2.0 would turn into "cannot find".
    let has_system_glib =
        std::path::Path::new("/usr/lib/aarch64-linux-gnu/libglib-2.0.so").exists();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64")
        && has_system_glib
    {
        println!("cargo:rustc-link-arg=-Wl,--no-as-needed");
        // Search the system multiarch dir FIRST: the conda env's gio carries a
        // relative `././libgobject` DT_NEEDED the linker rejects as "DSO missing"
        // (PIT-199 family, conda variant). gio-2.0 itself is needed too — the
        // portal objects reference g_dbus_proxy_call_with_unix_fd_list.
        println!("cargo:rustc-link-arg=-L/usr/lib/aarch64-linux-gnu");
        println!("cargo:rustc-link-arg=-lglib-2.0");
        println!("cargo:rustc-link-arg=-lgobject-2.0");
        println!("cargo:rustc-link-arg=-lgio-2.0");
        println!("cargo:rustc-link-arg=-Wl,--as-needed");
    }
}
