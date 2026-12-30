//! The shortcut that works in every app, and Escape while dictating.

use std::time::Instant;

use tauri::{AppHandle, Manager, Wry, plugin::TauriPlugin};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

use crate::dictation::{Dictation, Signal};

fn escape() -> Shortcut {
    Shortcut::new(None, Code::Escape)
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            let now = Instant::now();
            let signal = match event.state() {
                ShortcutState::Pressed if *shortcut == escape() => Signal::Cancel,
                ShortcutState::Released if *shortcut == escape() => return,
                ShortcutState::Pressed => Signal::Pressed(now),
                ShortcutState::Released => Signal::Released(now),
            };
            app.state::<Dictation>().send(signal);
        })
        .build()
}

pub fn register(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    app.global_shortcut()
        .register(shortcut)
        .map_err(|_| "That shortcut cannot be used. Another app may have it. Choose a different one.".into())
}

pub fn unregister(app: &AppHandle, shortcut: &str) {
    if app.global_shortcut().is_registered(shortcut) {
        _ = app.global_shortcut().unregister(shortcut);
    }
}

pub fn is_registered(app: &AppHandle, shortcut: &str) -> bool {
    app.global_shortcut().is_registered(shortcut)
}

/// Escape belongs to other apps, so it is taken only while there is something to cancel.
pub fn listen_for_escape(app: &AppHandle, listen: bool) {
    let shortcuts = app.global_shortcut();
    let result = if listen { shortcuts.register(escape()) } else { shortcuts.unregister(escape()) };
    if let Err(e) = result {
        eprintln!("escape: {e}");
    }
}
