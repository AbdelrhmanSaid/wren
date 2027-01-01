//! The small floating window with the waves. It is above every app, on every space, and takes neither clicks nor
//! the keyboard, so that the cursor stays where the text should go.

use tauri::{AppHandle, LogicalSize, Manager, Size, WebviewUrl};
use tauri_nspanel::objc2::MainThreadMarker;
use tauri_nspanel::objc2_app_kit::{NSEvent, NSScreen, NSWindow};
use tauri_nspanel::objc2_foundation::{NSPoint, NSPointInRect};
use tauri_nspanel::{CollectionBehavior, ManagerExt, PanelBuilder, PanelLevel, StyleMask};

const WIDTH: f64 = 420.0;
const HEIGHT: f64 = 88.0;

use panel::Pill;

/// On its own because the macro brings its own imports.
mod panel {
    tauri_nspanel::tauri_panel! {
        panel!(Pill {
            config: {
                can_become_key_window: false,
                can_become_main_window: false,
                is_floating_panel: true
            }
        })
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    PanelBuilder::<_, Pill>::new(app, "pill")
        .url(WebviewUrl::App("pill.html".into()))
        .title("Wren pill")
        .size(Size::Logical(LogicalSize::new(WIDTH, HEIGHT)))
        .level(PanelLevel::Status)
        .collection_behavior(
            CollectionBehavior::new().can_join_all_spaces().stationary().full_screen_auxiliary().ignores_cycle(),
        )
        .style_mask(StyleMask::empty().nonactivating_panel())
        .has_shadow(false)
        .opaque(false)
        .transparent(true)
        .hides_on_deactivate(false)
        .ignores_mouse_events(true)
        .no_activate(true)
        .with_window(|window| {
            window.decorations(false).transparent(true).visible(false).focused(false).skip_taskbar(true).background_throttling(
                tauri::utils::config::BackgroundThrottlingPolicy::Disabled,
            )
        })
        .build()?;
    Ok(())
}

/// Shows it at the bottom of the screen the mouse is on.
pub fn show(app: &AppHandle) {
    let handle = app.clone();
    _ = app.run_on_main_thread(move || {
        let Ok(panel) = handle.get_webview_panel("pill") else { return };
        if let (Some(main), Some(window)) = (MainThreadMarker::new(), handle.get_webview_window("pill")) {
            place(main, &window);
        }
        panel.order_front_regardless();
    });
}

fn place(main: MainThreadMarker, window: &tauri::WebviewWindow) {
    let mouse = NSEvent::mouseLocation();
    let screens = NSScreen::screens(main);
    let under_mouse = screens.iter().find(|s| NSPointInRect(mouse, s.frame()).into());
    let (Some(screen), Ok(window)) = (under_mouse.or_else(|| NSScreen::mainScreen(main)), window.ns_window()) else {
        return;
    };
    let free = screen.visibleFrame(); // without the Dock
    let corner = NSPoint::new(free.origin.x + (free.size.width - WIDTH) / 2.0, free.origin.y + 8.0);
    // SAFETY: tauri gives the window's own NSWindow, and this is the main thread.
    unsafe { &*(window as *const NSWindow) }.setFrameOrigin(corner);
}

pub fn hide(app: &AppHandle) {
    let handle = app.clone();
    _ = app.run_on_main_thread(move || {
        if let Ok(panel) = handle.get_webview_panel("pill") {
            panel.hide();
        }
    });
}
