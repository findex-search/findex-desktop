//! Context menus that follow the app's theme. On Windows, Slint shows context menus as native
//! Win32 menus, which stay light in a dark app; with `SLINT_NO_MUDA` set Slint draws them
//! itself, in the app's Palette, as on Linux.

/// Has Slint draw context menus itself. Call first thing in `main`, before any thread starts.
pub fn themed() {
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "setting an environment variable before any thread exists"
    )]
    // SAFETY: called at the start of `main`, before the UI, workers or any other thread start,
    // so nothing reads or writes the environment concurrently.
    unsafe {
        std::env::set_var("SLINT_NO_MUDA", "1");
    }
}
