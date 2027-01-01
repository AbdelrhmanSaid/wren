pub mod audio;
pub mod catalog;
pub mod clipboard;
pub mod dictation;
pub mod dictionary;
pub mod downloads;
pub mod engine;
pub mod language;
mod pill;
mod shortcut;
pub mod store;
mod system;
pub mod transcript;
mod updates;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{ActivationPolicy, AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, path::BaseDirectory};
use tauri_plugin_autostart::ManagerExt as _;

use audio::Microphone;
use catalog::Pack;
use dictation::{Dictation, Origin, Signal};
use dictionary::Entry;
use engine::{Engine, Update};
use store::{History, Settings, Store};
use system::Access;
use updates::{NewVersion, Updates};

pub struct Folders {
    /// Downloaded speech models.
    pub models: PathBuf,
}

/// Downloads under way, by pack.
#[derive(Default)]
struct Downloads(Mutex<HashMap<&'static str, Arc<Download>>>);

#[derive(Default)]
struct Download {
    cancelled: AtomicBool,
    received: AtomicU64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    version: String,
    new_version: Option<NewVersion>,
    settings: Settings,
    shortcut_works: bool,
    autostart: bool,
    microphone: Access,
    may_type: bool,
    packs: Vec<PackState>,
}

#[derive(Serialize)]
struct PackState {
    id: &'static str,
    bytes: u64,
    languages: Vec<LanguageState>,
    installed: bool,
    /// Bytes so far, while it is downloading.
    received: Option<u64>,
}

#[derive(Serialize)]
struct LanguageState {
    code: &'static str,
    name: &'static str,
    native: &'static str,
    variants: &'static [(&'static str, &'static str)],
}

/// Tells the window to read everything again.
fn changed(app: &AppHandle) {
    _ = app.emit_to("main", "changed", ());
}

/// Wren is in the Dock and in ⌘Tab only while its window is open. Otherwise it is just in the menu bar.
fn show_in_dock(app: &AppHandle, shown: bool) {
    _ = app.set_activation_policy(if shown { ActivationPolicy::Regular } else { ActivationPolicy::Accessory });
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        show_in_dock(app, true);
        _ = window.show();
        _ = window.unminimize();
        _ = window.set_focus();
    }
}

fn find_pack(id: &str) -> Result<&'static Pack, String> {
    catalog::pack(id).ok_or_else(|| format!("There is no model called {id}."))
}

/// Loads the model of the chosen language, if it is here, so that the first dictation starts at once.
fn prepare(app: &AppHandle) {
    let Some(pack) = app.state::<Store>().settings().language.as_deref().and_then(catalog::pack_with) else { return };
    let model = downloads::path(&app.state::<Folders>().models, pack);
    if model.exists() {
        app.state::<Engine>().prepare(model);
    }
}

// Commands that wait for a file, a dialog or another thread are `async`, so that they do not hold up the window.

#[tauri::command(async)]
fn snapshot(
    app: AppHandle,
    store: State<Store>,
    folders: State<Folders>,
    running: State<Downloads>,
    updates: State<Updates>,
) -> Snapshot {
    let settings = store.settings();
    let running = running.0.lock().unwrap();
    Snapshot {
        version: app.package_info().version.to_string(),
        new_version: updates.new_version(),
        shortcut_works: shortcut::is_registered(&app, &settings.shortcut),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        microphone: system::microphone(),
        may_type: system::may_type(),
        packs: catalog::PACKS
            .iter()
            .map(|p| PackState {
                id: p.id,
                bytes: p.bytes,
                languages: p
                    .languages
                    .iter()
                    .map(|l| LanguageState { code: l.code, name: l.name, native: l.native, variants: l.variants })
                    .collect(),
                installed: downloads::path(&folders.models, p).exists(),
                received: running.get(p.id).map(|d| d.received.load(Ordering::Relaxed)),
            })
            .collect(),
        settings,
    }
}

#[tauri::command(async)]
fn history(store: State<Store>) -> History {
    store.history()
}

#[tauri::command(async)]
fn set_language(app: AppHandle, store: State<Store>, code: String) -> Result<(), String> {
    catalog::pack_with(&code).ok_or("Wren does not know that language.")?;
    store.change(|s| {
        s.spoken.insert(code.clone());
        s.language = Some(code);
        s.automatic = false;
    })?;
    prepare(&app);
    update_menu(&app);
    changed(&app);
    Ok(())
}

/// Turns detection on or off.
#[tauri::command(async)]
fn set_automatic(app: AppHandle, store: State<Store>, folders: State<Folders>, on: bool) -> Result<(), String> {
    store.change(|s| {
        s.automatic = on;
        // Someone who downloaded a model speaks at least one of its languages. Which one is a guess: its first.
        for pack in catalog::PACKS.iter().filter(|p| on && downloads::path(&folders.models, p).exists()) {
            if !pack.languages.iter().any(|l| s.spoken.contains(l.code)) {
                s.spoken.insert(pack.languages[0].code.into());
            }
        }
    })?;
    update_menu(&app);
    changed(&app);
    Ok(())
}

/// Adds a language to those that can be detected, or takes it out.
#[tauri::command(async)]
fn set_spoken(app: AppHandle, store: State<Store>, language: String, spoken: bool) -> Result<(), String> {
    store.change(|s| if spoken { s.spoken.insert(language) } else { s.spoken.remove(&language) })?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn set_variant(app: AppHandle, store: State<Store>, language: String, variant: String) -> Result<(), String> {
    store.change(|s| s.variants.insert(language, variant))?;
    changed(&app);
    Ok(())
}

/// Returns when the model is there, or with the reason why not. A cancelled download is not an error.
#[tauri::command(async)]
fn download(app: AppHandle, folders: State<Folders>, running: State<Downloads>, id: String) -> Result<(), String> {
    #[derive(Clone, Serialize)]
    struct Progress {
        id: &'static str,
        received: u64,
    }

    let pack = find_pack(&id)?;
    let this = Arc::new(Download::default());
    {
        let mut running = running.0.lock().unwrap();
        if running.contains_key(pack.id) {
            return Ok(());
        }
        running.insert(pack.id, this.clone());
    }
    changed(&app);

    let told = Mutex::new(Instant::now());
    let result = downloads::fetch(catalog::SOURCE, pack, &folders.models, &this.cancelled, &|received| {
        this.received.store(received, Ordering::Relaxed);
        let mut told = told.lock().unwrap();
        if told.elapsed().as_millis() >= 80 {
            *told = Instant::now();
            _ = app.emit_to("main", "progress", Progress { id: pack.id, received });
        }
    });
    if this.cancelled.load(Ordering::Relaxed) {
        return Ok(()); // already taken off the list
    }
    running.0.lock().unwrap().remove(pack.id);
    prepare(&app);
    update_menu(&app);
    changed(&app);
    result
}

#[tauri::command(async)]
fn cancel_download(app: AppHandle, running: State<Downloads>, id: String) {
    if let Some(download) = running.0.lock().unwrap().remove(id.as_str()) {
        download.cancelled.store(true, Ordering::Relaxed);
    }
    changed(&app);
}

#[tauri::command(async)]
fn remove_pack(
    app: AppHandle,
    store: State<Store>,
    folders: State<Folders>,
    engine: State<Engine>,
    id: String,
) -> Result<(), String> {
    let pack = find_pack(&id)?;
    let model = downloads::path(&folders.models, pack);
    engine.forget(model.clone());
    std::fs::remove_file(model).map_err(|e| format!("The model could not be removed: {e}"))?;
    store.change(|s| s.spoken.retain(|spoken| pack.languages.iter().all(|l| l.code != spoken)))?;
    update_menu(&app);
    changed(&app);
    Ok(())
}

/// Adds an entry, or changes the one with this `id`.
#[tauri::command(async)]
fn save_entry(
    app: AppHandle,
    store: State<Store>,
    id: Option<u64>,
    heard: Option<String>,
    write: String,
) -> Result<(), String> {
    let tidy = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let write = tidy(&write);
    let heard = heard.map(|h| tidy(&h)).filter(|h| !h.is_empty() && *h != write);
    if write.is_empty() {
        return Err("Type the word to add.".into());
    }
    let entry = Entry { id: id.unwrap_or_else(store::now), heard, write };
    store.change(|s| {
        let spoken = entry.spoken().to_lowercase();
        if s.dictionary.iter().any(|e| e.id != entry.id && e.spoken().to_lowercase() == spoken) {
            return Err(format!("“{}” is already in your dictionary.", entry.spoken()));
        }
        match s.dictionary.iter_mut().find(|e| e.id == entry.id) {
            Some(existing) => *existing = entry,
            None => s.dictionary.push(entry),
        }
        Ok(())
    })??;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn remove_entry(app: AppHandle, store: State<Store>, id: u64) -> Result<(), String> {
    store.change(|s| s.dictionary.retain(|e| e.id != id))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn set_shortcut(app: AppHandle, store: State<Store>, shortcut: String) -> Result<(), String> {
    let old = store.settings().shortcut;
    shortcut::unregister(&app, &old);
    if let Err(e) = shortcut::register(&app, &shortcut) {
        _ = shortcut::register(&app, &old);
        return Err(e);
    }
    store.change(|s| s.shortcut = shortcut)?;
    changed(&app);
    Ok(())
}

/// While the user is choosing a new shortcut, pressing the old one must not start a dictation.
#[tauri::command(async)]
fn pause_shortcut(app: AppHandle, store: State<Store>, paused: bool) {
    let shortcut = store.settings().shortcut;
    if paused {
        shortcut::unregister(&app, &shortcut);
    } else if !shortcut::is_registered(&app, &shortcut) {
        _ = shortcut::register(&app, &shortcut);
    }
}

#[tauri::command(async)]
fn microphones() -> Vec<Microphone> {
    audio::microphones()
}

/// Chooses the microphone to use, or none for the one chosen in macOS.
#[tauri::command(async)]
fn set_microphone(app: AppHandle, store: State<Store>, microphone: Option<Microphone>) -> Result<(), String> {
    store.change(|s| s.microphone = microphone)?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn set_keep_history(app: AppHandle, store: State<Store>, keep: bool) -> Result<(), String> {
    store.change(|s| s.keep_history = keep)?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn remove_note(app: AppHandle, store: State<Store>, dictation: State<Dictation>, id: u64) -> Result<(), String> {
    if let Some(note) = store.history().notes.iter().find(|n| n.id == id) {
        dictation.forget(Some(&note.text));
    }
    store.change_history(|h| h.notes.retain(|n| n.id != id))?;
    update_menu(&app);
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn clear_history(app: AppHandle, store: State<Store>, dictation: State<Dictation>) -> Result<(), String> {
    dictation.forget(None);
    store.change_history(|h| h.notes.clear())?;
    update_menu(&app);
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let autostart = app.autolaunch();
    if on { autostart.enable() } else { autostart.disable() }.map_err(|e| format!("That could not be changed: {e}"))?;
    changed(&app);
    Ok(())
}

/// macOS asks only once. After that, the answer can be changed only in System Settings.
#[tauri::command(async)]
fn allow_microphone(app: AppHandle) {
    if system::microphone() == Access::Unasked {
        system::ask_for_microphone(move || changed(&app));
    } else {
        system::open_settings("Microphone");
    }
}

#[tauri::command(async)]
fn allow_typing() {
    system::ask_to_type();
    system::open_settings("Accessibility");
}

#[tauri::command(async)]
fn finish_onboarding(app: AppHandle, store: State<Store>) -> Result<(), String> {
    store.change(|s| s.onboarded = true)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn look_for_update(app: AppHandle) -> Result<(), String> {
    updates::look(&app).await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    updates::install(&app).await
}

#[tauri::command]
fn toggle_dictation(dictation: State<Dictation>) {
    dictation.send(Signal::Toggle(Origin::Window));
}

#[tauri::command]
fn cancel_dictation(dictation: State<Dictation>) {
    dictation.send(Signal::Cancel);
}

/// Copies the last text that was dictated.
#[tauri::command(async)]
fn copy_last(app: AppHandle, dictation: State<Dictation>) {
    if let Some(text) = dictation.last() {
        system::copy(&app, &text);
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let settings = app.state::<Store>().settings();
    let models = &app.state::<Folders>().models;
    let languages = Submenu::with_id(app, "languages", "Language", true)?;
    let installed = || catalog::PACKS.iter().filter(|p| downloads::path(models, p).exists()).flat_map(|p| p.languages);
    if installed().count() > 1 {
        languages.append(&CheckMenuItem::with_id(app, "automatic", "Automatic", true, settings.automatic, None::<&str>)?)?;
        languages.append(&PredefinedMenuItem::separator(app)?)?;
    }
    for language in installed() {
        let chosen = !settings.automatic && settings.language.as_deref() == Some(language.code);
        let id = format!("language:{}", language.code);
        languages.append(&CheckMenuItem::with_id(app, id, language.name, true, chosen, None::<&str>)?)?;
    }
    languages.set_enabled(installed().next().is_some())?;
    let spoken = app.state::<Dictation>().last().is_some();
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open Wren", true, None::<&str>)?,
            &MenuItem::with_id(app, "dictate", "Start or Stop Dictating", true, None::<&str>)?,
            &MenuItem::with_id(app, "copy-last", "Copy Last Dictation", spoken, None::<&str>)?,
            &languages,
            &PredefinedMenuItem::separator(app)?,
        ],
    )?;
    if let Some(new) = app.state::<Updates>().new_version() {
        menu.append(&MenuItem::with_id(app, "update", format!("Update to {}…", new.version), true, None::<&str>)?)?;
    }
    menu.append(&MenuItem::with_id(app, "quit", "Quit Wren", true, None::<&str>)?)?;
    Ok(menu)
}

fn update_menu(app: &AppHandle) {
    let handle = app.clone();
    _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (handle.tray_by_id("wren"), menu(&handle)) {
            _ = tray.set_menu(Some(menu));
        }
    });
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_nspanel::init())
        .plugin(shortcut::plugin())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .setup(|app| {
            let app = app.handle();
            let data = app.path().app_data_dir()?;
            let store = Store::open(&data);
            let models = data.join("models");
            downloads::clean(&models);
            app.manage(Folders { models });
            app.manage(Downloads::default());
            app.manage(Updates::default());

            let updates = app.clone();
            let helpers = app.path().resolve("models", BaseDirectory::Resource)?;
            app.manage(Engine::spawn(&helpers, move |update| match update {
                Update::Lost { message, said } => updates.state::<Dictation>().send(Signal::Lost { message, said }),
                update => _ = updates.emit("recording", update),
            }));

            let settings = store.settings();
            app.manage(store);
            app.manage(Dictation::spawn(app.clone()));
            prepare(app);
            if let Err(e) = shortcut::register(app, &settings.shortcut) {
                eprintln!("{e}"); // the window says so too
            }
            pill::create(app)?;

            TrayIconBuilder::with_id("wren")
                .icon_templated(tauri::include_image!("icons/tray.png"))
                .tooltip("Wren")
                .menu(&menu(app)?)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    "dictate" => app.state::<Dictation>().send(Signal::Toggle(Origin::Shortcut)),
                    "automatic" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let on = !app.state::<Store>().settings().automatic;
                            set_automatic(app.clone(), app.state(), app.state(), on)
                        });
                    }
                    "update" => {
                        show_main(app);
                        _ = app.emit_to("main", "see-update", ());
                    }
                    "copy-last" => copy_last(app.clone(), app.state()),
                    "quit" => app.state::<Dictation>().send(Signal::Quit),
                    id => {
                        if let Some(code) = id.strip_prefix("language:") {
                            let (app, code) = (app.clone(), code.to_string());
                            std::thread::spawn(move || set_language(app.clone(), app.state(), code));
                        }
                    }
                })
                .build(app)?;
            updates::watch(app);

            // Started with the computer, it waits quietly in the menu bar.
            if settings.onboarded && std::env::args().any(|a| a == "--hidden") {
                show_in_dock(app, false);
            } else {
                show_main(app);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window leaves the shortcut working.
            if let (WindowEvent::CloseRequested { api, .. }, "main") = (event, window.label()) {
                api.prevent_close();
                _ = window.hide();
                show_in_dock(window.app_handle(), false);
                system::step_back(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            history,
            set_language,
            set_automatic,
            set_spoken,
            set_variant,
            download,
            cancel_download,
            remove_pack,
            save_entry,
            remove_entry,
            set_shortcut,
            pause_shortcut,
            microphones,
            set_microphone,
            set_keep_history,
            remove_note,
            clear_history,
            set_autostart,
            allow_microphone,
            allow_typing,
            finish_onboarding,
            look_for_update,
            install_update,
            toggle_dictation,
            cancel_dictation,
            copy_last
        ])
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            if let RunEvent::Reopen { .. } = event {
                show_main(app);
            }
        });
}
