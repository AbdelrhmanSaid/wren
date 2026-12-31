//! New versions of Wren itself. They are looked for in the background, but installed only when the user asks. What
//! arrives has to be signed with the key in `tauri.conf.json`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, async_runtime};
use tauri_plugin_updater::{Update, UpdaterExt as _};

use crate::dictation::Dictation;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
pub struct Updates(Mutex<State>);

#[derive(Default)]
struct State {
    found: Option<Update>,
    /// How much of it has arrived, from 0 to 1, while it is being installed.
    part: Option<f64>,
}

/// What the window shows.
#[derive(Serialize)]
pub struct NewVersion {
    pub version: String,
    part: Option<f64>,
}

impl Updates {
    pub fn new_version(&self) -> Option<NewVersion> {
        let state = self.0.lock().unwrap();
        state.found.as_ref().map(|u| NewVersion { version: u.version.clone(), part: state.part })
    }
}

/// Looks for new versions from now on. A build made for development is left alone.
pub fn watch(app: &AppHandle) {
    if tauri::is_dev() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            // Being offline is no reason to bother anyone.
            _ = async_runtime::block_on(look(&app));
            std::thread::sleep(EVERY);
        }
    });
}

/// Looks for a new version. That there is none is not an error.
pub async fn look(app: &AppHandle) -> Result<(), String> {
    let failed = |e: tauri_plugin_updater::Error| {
        eprintln!("Looking for a new version: {e}");
        "Wren could not look for a new version. Check your internet connection and try again.".to_string()
    };
    let updater = app.updater_builder().timeout(Duration::from_secs(30)).build().map_err(failed)?;
    let found = updater.check().await.map_err(failed)?;
    {
        let updates = app.state::<Updates>();
        let mut state = updates.0.lock().unwrap();
        if state.part.is_some() {
            return Ok(()); // one is being installed already
        }
        state.found = found;
    }
    crate::update_menu(app);
    crate::changed(app);
    Ok(())
}

/// Installs the version that was found, and starts it. Returns only if that did not work.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    if tauri::is_dev() {
        return Err("This is a development build. It cannot replace itself.".into());
    }
    let update = {
        let updates = app.state::<Updates>();
        let mut state = updates.0.lock().unwrap();
        let Some(update) = state.found.clone().filter(|_| state.part.is_none()) else { return Ok(()) };
        state.part = Some(0.0);
        update
    };
    crate::changed(app);
    let result = replace(app, update).await;
    app.state::<Updates>().0.lock().unwrap().part = None;
    crate::changed(app);
    result
}

async fn replace(app: &AppHandle, mut update: Update) -> Result<(), String> {
    update.timeout = Some(Duration::from_secs(30 * 60));
    let (mut received, mut told) = (0, Instant::now());
    let progress = |bytes: usize, all: Option<u64>| {
        received += bytes as u64;
        let part = all.map_or(0.0, |all| received as f64 / all.max(1) as f64).min(1.0);
        if part == 1.0 || told.elapsed().as_millis() >= 80 {
            told = Instant::now();
            app.state::<Updates>().0.lock().unwrap().part = Some(part);
            _ = app.emit_to("main", "updating", part);
        }
    };
    let package = update.download(progress, || {}).await.map_err(|e| {
        eprintln!("Downloading the new version: {e}");
        "The new version could not be downloaded. Check your internet connection and try again.".to_string()
    })?;

    let app = app.clone();
    let installed = async_runtime::spawn_blocking(move || -> Result<(), String> {
        app.state::<Dictation>().wait();
        update.install(package).map_err(|e| e.to_string())?;
        app.state::<Dictation>().wait(); // one may have started in the meantime
        app.restart()
    });
    let failed = match installed.await {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(e)) => e,
        Err(e) => e.to_string(),
    };
    eprintln!("Installing the new version: {failed}");
    Err("The new version could not be installed. Make sure that Wren is in your Applications folder.".into())
}
