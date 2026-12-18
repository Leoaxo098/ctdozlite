//! Deferred window raise after tray / second-instance show.
//!
//! X11: winit ignores `Focus` while visibility is still `YesWait` after `Visible(true)`.
//! Wayland: winit `focus_window` is a no-op; Plasma tray clicks supply an XDG token via
//! SNI `ProvideXdgActivationToken`, which we feed into `xdg_activation_v1.activate` on
//! the live surface (guest connection on winit's `wl_display`). Without a token we fall
//! back to Informational attention (compositor-issued token; weak under FSP).
//!
//! Activate on the tray thread with cached `wl_display`/`wl_surface` pointers: egui may
//! not run `App::update` while the window is unfocused, so a UI-only feed misses the token.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

static ACTIVATE_RETRIES: AtomicU8 = AtomicU8::new(0);
static PENDING_XDG_TOKEN: Mutex<Option<String>> = Mutex::new(None);
/// `(wl_display*, wl_surface*)` as usize — refreshed from the UI thread.
static WAYLAND_PTRS: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// Store an XDG activation token from the tray host (Plasma/GNOME).
pub fn store_xdg_activation_token(token: Option<String>) {
    if let Some(token) = token {
        if let Ok(mut slot) = PENDING_XDG_TOKEN.lock() {
            *slot = Some(token);
        }
    }
}

/// Read ksni's current-event token (tray thread only).
///
/// Single read only: ksni exposes the token inside the synchronous Activate
/// callback, and sleeping here would block the same runtime that dispatches
/// `ProvideXdgActivationToken`. A miss falls back to Informational attention.
#[cfg(target_os = "linux")]
pub fn capture_ksni_xdg_token() {
    store_xdg_activation_token(ksni::current_xdg_activation_token());
}

/// Take a stored XDG activation token, if any.
pub fn take_xdg_activation_token() -> Option<String> {
    PENDING_XDG_TOKEN.lock().ok().and_then(|mut g| g.take())
}

fn has_pending_xdg_token() -> bool {
    PENDING_XDG_TOKEN
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|_| ()))
        .is_some()
}

/// Drop cached Wayland pointers before the window/display is destroyed.
#[cfg(target_os = "linux")]
pub fn clear_wayland_handles() {
    if let Ok(mut slot) = WAYLAND_PTRS.lock() {
        *slot = None;
    }
}

/// Refresh cached Wayland display/surface pointers (UI thread).
#[cfg(target_os = "linux")]
pub fn cache_wayland_handles(
    window: &(impl raw_window_handle::HasDisplayHandle + raw_window_handle::HasWindowHandle),
) {
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
    let Ok(display) = window.display_handle() else {
        return;
    };
    let Ok(surface) = window.window_handle() else {
        return;
    };
    let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(s)) =
        (display.as_raw(), surface.as_raw())
    else {
        return;
    };
    if let Ok(mut slot) = WAYLAND_PTRS.lock() {
        *slot = Some((d.display.as_ptr() as usize, s.surface.as_ptr() as usize));
    }
}

/// Consume one activate-retry slot (once per UI frame that retries raise/focus).
pub fn take_activate_retry() -> bool {
    loop {
        let cur = ACTIVATE_RETRIES.load(Ordering::Acquire);
        if cur == 0 {
            return false;
        }
        if ACTIVATE_RETRIES
            .compare_exchange(cur, cur - 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return true;
        }
    }
}

/// Visible + unminimize + Normal level + Focus, then retry Focus for a few frames.
///
/// `arm_wayland_attention`: when true on Wayland, also send Informational attention.
/// Callers must decide from the activation *outcome* (not from token presence): skip
/// after a successful `xdg_activation.activate`, arm when activate did not run or failed.
pub fn request_show_window(ctx: &eframe::egui::Context, arm_wayland_attention: bool) {
    ACTIVATE_RETRIES.store(3, Ordering::Release);
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::WindowLevel(
        eframe::egui::viewport::WindowLevel::Normal,
    ));
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
    if arm_wayland_attention && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestUserAttention(
            eframe::egui::UserAttentionType::Informational,
        ));
    }
    ctx.request_repaint();
}

/// Activate immediately on the tray thread using cached surface pointers.
/// Returns whether `xdg_activation.activate` was submitted successfully.
#[cfg(target_os = "linux")]
pub fn try_activate_pending_on_cached_surface() -> bool {
    if !has_pending_xdg_token() {
        return false;
    }
    let Some((display, surface)) = (WAYLAND_PTRS.lock().ok().and_then(|g| *g)) else {
        return false;
    };
    let Some(token) = take_xdg_activation_token() else {
        return false;
    };
    if wayland_activate::activate_ptrs(display, surface, &token, true) {
        true
    } else {
        store_xdg_activation_token(Some(token));
        false
    }
}

/// UI thread: cache handles; feed any leftover token if tray activate could not.
/// Arms Attention when a leftover token's activate attempt fails locally.
///
/// Never runs a registry roundtrip here — that blocks input/render. Leftover
/// tokens wait until the global name is already known from a tray-thread discover.
#[cfg(target_os = "linux")]
pub fn on_ui_frame(
    ctx: &eframe::egui::Context,
    window: &(impl raw_window_handle::HasDisplayHandle + raw_window_handle::HasWindowHandle),
) {
    cache_wayland_handles(window);
    if !wayland_activate::activation_global_ready() {
        return;
    }
    if let Some(token) = take_xdg_activation_token() {
        if !activate_wayland_with_token(window, &token) {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestUserAttention(
                eframe::egui::UserAttentionType::Informational,
            ));
        }
    }
}

/// Feed a compositor-issued XDG token into `xdg_activation_v1.activate` for this window.
/// UI callers must only use this when [`wayland_activate::activation_global_ready`].
#[cfg(target_os = "linux")]
pub fn activate_wayland_with_token(
    window: &(impl raw_window_handle::HasDisplayHandle + raw_window_handle::HasWindowHandle),
    token: &str,
) -> bool {
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
    let Ok(display) = window.display_handle() else {
        return false;
    };
    let Ok(surface) = window.window_handle() else {
        return false;
    };
    let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(s)) =
        (display.as_raw(), surface.as_raw())
    else {
        return false;
    };
    wayland_activate::activate_ptrs(
        d.display.as_ptr() as usize,
        s.surface.as_ptr() as usize,
        token,
        false,
    )
}

#[cfg(target_os = "linux")]
mod wayland_activate {
    use std::sync::atomic::{AtomicU32, Ordering};

    use wayland_client::{
        delegate_noop,
        protocol::{wl_registry, wl_surface},
        Connection, Dispatch, Proxy, QueueHandle,
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

    /// Compositor global name for `xdg_activation_v1` (0 = unknown). Reused so later
    /// activates can bind without another blocking registry roundtrip.
    static XDG_ACTIVATION_GLOBAL: AtomicU32 = AtomicU32::new(0);

    pub(super) fn activation_global_ready() -> bool {
        XDG_ACTIVATION_GLOBAL.load(Ordering::Acquire) != 0
    }

    #[derive(Default)]
    struct Globals {
        activation_name: Option<u32>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
        fn event(
            state: &mut Self,
            _: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version: _,
            } = event
            {
                if interface == "xdg_activation_v1" {
                    state.activation_name = Some(name);
                }
            }
        }
    }

    delegate_noop!(Globals: ignore XdgActivationV1);
    delegate_noop!(Globals: ignore wl_surface::WlSurface);

    /// `allow_roundtrip`: tray thread may discover the global; UI must pass false.
    pub(super) fn activate_ptrs(
        display: usize,
        surface: usize,
        token: &str,
        allow_roundtrip: bool,
    ) -> bool {
        if display == 0 || surface == 0 {
            return false;
        }
        // SAFETY: pointers from a live eframe Wayland window (UI-cached). Guest
        // backend must not disconnect the display or destroy the surface.
        let backend = unsafe {
            wayland_backend::client::Backend::from_foreign_display(display as *mut _)
        };
        let connection = Connection::from_backend(backend);
        let Ok(surface_id) = (unsafe {
            wayland_backend::client::ObjectId::from_ptr(
                wl_surface::WlSurface::interface(),
                surface as *mut _,
            )
        }) else {
            return false;
        };
        let Ok(surface) = wl_surface::WlSurface::from_id(&connection, surface_id) else {
            return false;
        };

        let mut queue = connection.new_event_queue();
        let handle = queue.handle();
        let global_name = match XDG_ACTIVATION_GLOBAL.load(Ordering::Acquire) {
            0 if !allow_roundtrip => return false,
            0 => {
                let registry = connection.display().get_registry(&handle, ());
                let mut globals = Globals::default();
                if queue.roundtrip(&mut globals).is_err() {
                    return false;
                }
                let Some(name) = globals.activation_name else {
                    return false;
                };
                XDG_ACTIVATION_GLOBAL.store(name, Ordering::Release);
                drop(registry);
                name
            }
            name => name,
        };

        let registry = connection.display().get_registry(&handle, ());
        let activation: XdgActivationV1 = registry.bind(global_name, 1, &handle, ());
        drop(registry);
        activation.activate(token.to_owned(), &surface);
        // Guest Drop does not send protocol destructors — destroy explicitly.
        activation.destroy();
        connection.flush().is_ok()
    }
}
