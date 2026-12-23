//! Which GPU renderers startup tries, when trying the next one can help,
//! and which GPU and backends wgpu asks for.

use eframe::egui_wgpu::{
    wgpu::{Backends, PowerPreference},
    WgpuConfiguration, WgpuSetup,
};
use eframe::Renderer;

/// Tried in order when `--renderer=` does not force one: wgpu, then glow
/// (OpenGL) for machines whose drivers wgpu cannot use.
const DEFAULT_RENDERERS: [Renderer; 2] = [Renderer::Wgpu, Renderer::Glow];

const RENDERER_FLAG: &str = "--renderer=";

/// The renderer `--renderer=<name>` forces, if the arguments name a known one.
pub(crate) fn forced_renderer(args: impl IntoIterator<Item = String>) -> Option<Renderer> {
    let arg = args
        .into_iter()
        .find_map(|arg| arg.strip_prefix(RENDERER_FLAG).map(str::to_ascii_lowercase))?;
    match arg.as_str() {
        "glow" | "gl" | "opengl" => Some(Renderer::Glow),
        "wgpu" => Some(Renderer::Wgpu),
        _ => None,
    }
}

/// The renderers to try, in order.
pub(crate) fn renderers_to_try(forced: Option<Renderer>) -> Vec<Renderer> {
    match forced {
        Some(renderer) => vec![renderer],
        None => DEFAULT_RENDERERS.to_vec(),
    }
}

/// Whether another renderer could start where this error stopped one.
///
/// Only a renderer's own failure qualifies. A window system that cannot
/// start (no display, for example) or an app that fails to build fails every
/// renderer alike, and winit refuses to create a second event loop after a
/// failed first, so retrying would only replace the real error with
/// "EventLoop can't be recreated".
pub(crate) fn another_renderer_may_help(err: &eframe::Error) -> bool {
    !matches!(
        err,
        eframe::Error::WinitEventLoop(_) | eframe::Error::AppCreation(_)
    )
}

/// The GPU wgpu asks for when `WGPU_POWER_PREF` doesn't say. On Linux the
/// integrated one: on a hybrid laptop the discrete GPU's driver (PRIME
/// offload) is where Linux desktops most often fail or flicker, and a
/// terminal needs no more than the integrated GPU gives. With only one GPU,
/// either preference picks it. Elsewhere, eframe's choice.
const DEFAULT_POWER_PREFERENCE: PowerPreference = if cfg!(target_os = "linux") {
    PowerPreference::LowPower
} else {
    PowerPreference::HighPerformance
};

/// The power preference to use: the user's (`WGPU_POWER_PREF`), else ours.
pub(crate) fn power_preference(from_env: Option<PowerPreference>) -> PowerPreference {
    from_env.unwrap_or(DEFAULT_POWER_PREFERENCE)
}

/// What the X server the window opens on means for wgpu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum XServer {
    /// The window opens on Wayland (or not on Linux).
    NotInUse,
    WithPresent,
    /// No Present extension (seen with Xinerama over two screens).
    WithoutPresent,
}

/// The wgpu backends to allow: `WGPU_BACKEND`'s when the user set it, else
/// eframe's (`default`) without Vulkan on an X server that has no Present
/// extension. There Mesa's Vulkan X11 swapchain (lavapipe, `wsi_common_x11`)
/// sends a Present request without checking the server has it; libxcb then
/// shuts the X connection the app shares, winit panics on its next request,
/// and not even glow can start on the dead connection. wgpu's GL backend
/// draws there.
pub(crate) fn wgpu_backends(
    default: Backends,
    from_env: Option<Backends>,
    server: XServer,
) -> Backends {
    if let Some(chosen) = from_env {
        return chosen;
    }
    match server {
        XServer::WithoutPresent => {
            let rest = default.difference(Backends::VULKAN);
            if rest.is_empty() {
                Backends::GL
            } else {
                rest
            }
        }
        XServer::WithPresent | XServer::NotInUse => default,
    }
}

/// Whether winit opens its window on X11: as winit decides, Wayland first
/// (`WAYLAND_DISPLAY`, then `WAYLAND_SOCKET`), else X11 by `DISPLAY`; an
/// empty variable counts as unset.
pub(crate) fn winit_uses_x11(
    wayland_display: Option<&str>,
    wayland_socket: Option<&str>,
    display: Option<&str>,
) -> bool {
    let set = |var: Option<&str>| var.is_some_and(|v| !v.is_empty());
    !set(wayland_display) && !set(wayland_socket) && set(display)
}

/// The X server this process's window would open on, asked once however
/// many renderers startup tries.
fn x_server() -> XServer {
    static SERVER: std::sync::OnceLock<XServer> = std::sync::OnceLock::new();
    *SERVER.get_or_init(ask_x_server)
}

fn ask_x_server() -> XServer {
    let var = |name| std::env::var(name).ok();
    let x11 = winit_uses_x11(
        var("WAYLAND_DISPLAY").as_deref(),
        var("WAYLAND_SOCKET").as_deref(),
        var("DISPLAY").as_deref(),
    );
    if !x11 {
        return XServer::NotInUse;
    }
    match crate::x11_probe::default_display_has_present() {
        Some(true) => XServer::WithPresent,
        Some(false) => XServer::WithoutPresent,
        // No answer (no libX11, the server refused): winit will fail or
        // succeed on its own, and nothing points at Vulkan.
        None => XServer::NotInUse,
    }
}

/// eframe's wgpu options with our power preference.
pub(crate) fn wgpu_options() -> WgpuConfiguration {
    let mut options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        setup.power_preference = power_preference(PowerPreference::from_env());
        let server = x_server();
        let from_env = Backends::from_env();
        let backends = &mut setup.instance_descriptor.backends;
        *backends = wgpu_backends(*backends, from_env, server);
        if server == XServer::WithoutPresent {
            if from_env.is_some_and(|set| set.contains(Backends::VULKAN)) {
                log::warn!(
                    "wgpu: WGPU_BACKEND asks for Vulkan, but the X server has no Present \
                     extension, where Mesa's Vulkan driver can drop the X connection"
                );
            } else {
                log::info!("wgpu: the X server has no Present extension; not using Vulkan");
            }
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    /// eframe's own default when `WGPU_BACKEND` is unset.
    const EFRAME_BACKENDS: Backends = Backends::PRIMARY.union(Backends::GL);

    /// Mesa's Vulkan X11 swapchain asks for Present without checking the
    /// server has it; libxcb then shuts the app's X connection, and winit
    /// panics on its next request (seen with Xinerama over two screens).
    #[test]
    fn an_x_server_without_present_keeps_wgpu_off_vulkan() {
        let backends = wgpu_backends(EFRAME_BACKENDS, None, XServer::WithoutPresent);
        assert!(!backends.contains(Backends::VULKAN), "{backends:?}");
        assert!(backends.contains(Backends::GL), "{backends:?}");
    }

    #[test]
    fn a_set_wgpu_backend_wins() {
        let backends = wgpu_backends(
            EFRAME_BACKENDS,
            Some(Backends::VULKAN),
            XServer::WithoutPresent,
        );
        assert_eq!(backends, Backends::VULKAN);
    }

    #[test]
    fn other_displays_keep_every_backend() {
        for server in [XServer::WithPresent, XServer::NotInUse] {
            assert_eq!(
                wgpu_backends(EFRAME_BACKENDS, None, server),
                EFRAME_BACKENDS
            );
        }
    }

    /// The same rule winit follows: Wayland first, then X11 via `DISPLAY`;
    /// empty variables count as unset.
    #[test]
    fn x11_is_used_only_without_wayland() {
        let on = |wayland: Option<&str>, socket: Option<&str>, display: Option<&str>| {
            winit_uses_x11(wayland, socket, display)
        };
        assert!(on(None, None, Some(":0")));
        assert!(on(Some(""), Some(""), Some(":0")));
        assert!(!on(Some("wayland-0"), None, Some(":0")));
        assert!(!on(None, Some("3"), Some(":0")));
        assert!(!on(None, None, None));
        assert!(!on(None, None, Some("")));
    }

    #[test]
    fn a_set_power_preference_wins() {
        for pref in [PowerPreference::HighPerformance, PowerPreference::LowPower] {
            assert_eq!(power_preference(Some(pref)), pref);
        }
    }

    #[test]
    fn linux_prefers_the_integrated_gpu() {
        let expected = if cfg!(target_os = "linux") {
            PowerPreference::LowPower
        } else {
            PowerPreference::HighPerformance
        };
        assert_eq!(power_preference(None), expected);
    }

    #[test]
    fn the_wgpu_options_carry_the_power_preference() {
        let WgpuSetup::CreateNew(setup) = wgpu_options().wgpu_setup else {
            panic!("expected a new wgpu setup");
        };
        assert_eq!(
            setup.power_preference,
            power_preference(PowerPreference::from_env())
        );
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn wgpu_then_glow_by_default() {
        assert_eq!(renderers_to_try(None), vec![Renderer::Wgpu, Renderer::Glow]);
    }

    #[test]
    fn a_forced_renderer_is_the_only_one_tried() {
        assert_eq!(renderers_to_try(Some(Renderer::Glow)), vec![Renderer::Glow]);
    }

    #[test]
    fn renderer_flag_names_are_case_insensitive() {
        for name in ["glow", "GL", "OpenGL"] {
            let flag = format!("{RENDERER_FLAG}{name}");
            assert_eq!(
                forced_renderer(args(&["ts", &flag])),
                Some(Renderer::Glow),
                "{name}"
            );
        }
        assert_eq!(
            forced_renderer(args(&["ts", "--renderer=WGPU"])),
            Some(Renderer::Wgpu)
        );
    }

    #[test]
    fn unknown_or_absent_renderer_flag_forces_nothing() {
        assert_eq!(forced_renderer(args(&["ts", "--renderer=vulkan"])), None);
        assert_eq!(forced_renderer(args(&["ts", "--no-singleton"])), None);
    }

    #[test]
    fn a_renderer_failure_falls_back() {
        let err = eframe::Error::Wgpu(eframe::egui_wgpu::WgpuError::NoSurfaceFormatsAvailable);
        assert!(another_renderer_may_help(&err));
    }

    #[test]
    fn a_window_system_that_cannot_start_does_not_fall_back() {
        let err = eframe::Error::WinitEventLoop(winit::error::EventLoopError::RecreationAttempt);
        assert!(!another_renderer_may_help(&err));
        let err = eframe::Error::WinitEventLoop(winit::error::EventLoopError::ExitFailure(1));
        assert!(!another_renderer_may_help(&err));
    }

    #[test]
    fn an_app_that_fails_to_build_does_not_fall_back() {
        let err = eframe::Error::AppCreation("settings unreadable".into());
        assert!(!another_renderer_may_help(&err));
    }
}
