//! Asks the X server about itself before winit opens the window on it
//! (libX11 loaded at runtime, as winit and `os_cursor` do), on a connection
//! of its own that is closed again at once.

/// Whether the X server `$DISPLAY` names has the Present extension, which
/// Mesa's Vulkan X11 swapchain uses without checking for it
/// (`renderer_choice::wgpu_backends`). `None` when there is no answer: no
/// libX11, no `$DISPLAY`, or no server there.
pub(crate) fn default_display_has_present() -> Option<bool> {
    imp::has_extension(None, PRESENT)
}

/// The Present extension's name, as X servers list it.
const PRESENT: &std::ffi::CStr = c"Present";

#[cfg(target_os = "linux")]
mod imp {
    use std::ffi::CStr;
    use x11_dl::xlib;

    /// Whether the X server `display` names (`None`: `$DISPLAY`) lists the
    /// extension `name`.
    pub(super) fn has_extension(display: Option<&CStr>, name: &CStr) -> Option<bool> {
        let lib = xlib::Xlib::open().ok()?;
        // SAFETY: a NUL-terminated display name, or null for $DISPLAY;
        // XOpenDisplay gives null when there is no server to talk to.
        let connection =
            unsafe { (lib.XOpenDisplay)(display.map_or(std::ptr::null(), CStr::as_ptr)) };
        if connection.is_null() {
            return None;
        }
        let (mut opcode, mut first_event, mut first_error) = (0, 0, 0);
        // SAFETY: a live connection, a NUL-terminated name and valid
        // out-pointers; the connection is closed once, here.
        let found = unsafe {
            let found = (lib.XQueryExtension)(
                connection,
                name.as_ptr(),
                &mut opcode,
                &mut first_event,
                &mut first_error,
            );
            (lib.XCloseDisplay)(connection);
            found
        };
        Some(found != 0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// No server there: no answer, and nothing to close (XCloseDisplay
        /// on null crashes).
        #[test]
        fn no_server_gives_no_answer() {
            assert_eq!(has_extension(Some(c":4242"), super::super::PRESENT), None);
        }

        /// With a server (CI's Xvfb, a desktop), an extension every server
        /// has is found and a made-up one is not.
        #[test]
        fn a_server_lists_its_extensions() {
            let Some(big_requests) = has_extension(None, c"BIG-REQUESTS") else {
                return; // no X server here
            };
            assert!(big_requests);
            assert_eq!(has_extension(None, c"NO-SUCH-EXTENSION"), Some(false));
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    /// No X server on this platform's own windows.
    pub(super) fn has_extension(
        _display: Option<&std::ffi::CStr>,
        _name: &std::ffi::CStr,
    ) -> Option<bool> {
        None
    }
}
