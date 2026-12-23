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

    /// One connection to an X server, closed when dropped.
    struct Probe {
        lib: xlib::Xlib,
        display: *mut xlib::Display,
    }

    impl Probe {
        /// A connection to the server `display` names (`None`: `$DISPLAY`);
        /// none without libX11 or a server there.
        fn open(display: Option<&CStr>) -> Option<Probe> {
            let lib = xlib::Xlib::open().ok()?;
            // SAFETY: a NUL-terminated display name, or null for $DISPLAY;
            // XOpenDisplay gives null when there is no server to talk to.
            let display =
                unsafe { (lib.XOpenDisplay)(display.map_or(std::ptr::null(), CStr::as_ptr)) };
            // Null is never kept, so Drop never hands XCloseDisplay one. The
            // Probe is built only after the check: `then_some` would build
            // (and drop, closing null) it either way.
            if display.is_null() {
                return None;
            }
            Some(Probe { lib, display })
        }

        /// Whether the server lists the extension `name`.
        fn has(&self, name: &CStr) -> bool {
            let (mut opcode, mut first_event, mut first_error) = (0, 0, 0);
            // SAFETY: a live connection, a NUL-terminated name and valid
            // out-pointers.
            let found = unsafe {
                (self.lib.XQueryExtension)(
                    self.display,
                    name.as_ptr(),
                    &mut opcode,
                    &mut first_event,
                    &mut first_error,
                )
            };
            found != 0
        }
    }

    impl Drop for Probe {
        fn drop(&mut self) {
            // SAFETY: `display` came from XOpenDisplay, is not null, and is
            // closed once, here.
            unsafe {
                (self.lib.XCloseDisplay)(self.display);
            }
        }
    }

    /// Whether the X server `display` names (`None`: `$DISPLAY`) lists the
    /// extension `name`.
    pub(super) fn has_extension(display: Option<&CStr>, name: &CStr) -> Option<bool> {
        Some(Probe::open(display)?.has(name))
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
        /// has is found and a made-up one is not. Both are asked on one
        /// connection: a server whose last client leaves resets, and a
        /// second connection made then can fail.
        #[test]
        fn a_server_lists_its_extensions() {
            let Some(probe) = Probe::open(None) else {
                return; // no X server here
            };
            assert!(probe.has(c"BIG-REQUESTS"));
            assert!(!probe.has(c"NO-SUCH-EXTENSION"));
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
