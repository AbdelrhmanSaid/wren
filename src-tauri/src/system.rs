//! What macOS has to allow, and typing into other apps.

use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::runtime::Bool;
use objc2_app_kit::{NSApplication, NSEvent};
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use serde::Serialize;
use tauri::AppHandle;

use crate::clipboard;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    Unasked,
    Denied,
    Granted,
}

pub fn microphone() -> Access {
    // SAFETY: a constant of the framework, and a call without preconditions.
    let status = unsafe { AVMediaTypeAudio.map(|audio| AVCaptureDevice::authorizationStatusForMediaType(audio)) };
    match status {
        Some(AVAuthorizationStatus::Authorized) => Access::Granted,
        Some(AVAuthorizationStatus::NotDetermined) => Access::Unasked,
        _ => Access::Denied,
    }
}

/// Lets macOS ask the user. `then` runs once they have answered.
pub fn ask_for_microphone(then: impl Fn() + Send + 'static) {
    let answered = RcBlock::new(move |_: Bool| then());
    // SAFETY: as above; the block is copied by the callee.
    unsafe {
        if let Some(audio) = AVMediaTypeAudio {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered);
        }
    }
}

/// Whether Wren may press keys in other apps.
pub fn may_type() -> bool {
    // SAFETY: a call without preconditions.
    unsafe { AXIsProcessTrusted() }
}

/// Puts Wren on the list in System Settings, with macOS's own explanation.
pub fn ask_to_type() {
    // SAFETY: the dictionary has the documented key and value types.
    unsafe {
        let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
}

pub fn open_settings(pane: &str) {
    let url = format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{pane}");
    if let Err(e) = std::process::Command::new("open").arg(url).status() {
        eprintln!("System Settings: {e}");
    }
}

/// Makes the app the user was in before active again. Our windows that are open stay as they are.
pub fn step_back(app: &AppHandle) {
    let later = |app: &AppHandle, act: fn(&NSApplication)| {
        _ = app.run_on_main_thread(move || {
            if let Some(main) = MainThreadMarker::new() {
                act(&NSApplication::sharedApplication(main));
            }
        });
    };
    // Hiding is what hands over to the previous app, but a hidden app cannot show the pill.
    later(app, |ns| ns.hide(None));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        later(&app, |ns| ns.unhideWithoutActivation());
    });
}

/// How long an app may take to read the text that is pasted into it.
const PATIENCE: Duration = Duration::from_secs(3);

/// The last paste, until the clipboard has its own content back.
static PASTING: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// Returns once the clipboard is not lent to a paste any more. Not for the main thread.
pub fn settle() {
    let pasting = PASTING.lock().unwrap().take();
    if let Some(pasting) = pasting {
        _ = pasting.join();
    }
}

pub fn copy(app: &AppHandle, text: &str) {
    let text = text.to_owned();
    _ = app.run_on_main_thread(move || clipboard::put(&text));
}

/// Types `text` where the cursor is, by pasting it: that works in nearly every app, at any length and in any script.
/// The clipboard gets back what it had once the app has read the text. If none reads it, the text stays there and
/// `unread` runs. False if the keys could not be pressed. Not for the main thread, as it waits.
pub fn type_text(app: &AppHandle, text: &str, unread: impl FnOnce() + Send + 'static) -> bool {
    // A slow app may still be about to read the text before this one.
    settle();

    // The shortcut may still be held down, and its keys would turn ⌘V into something else.
    let patience = Instant::now() + Duration::from_secs(2);
    let held = CGEventFlags::MaskShift | CGEventFlags::MaskControl | CGEventFlags::MaskAlternate | CGEventFlags::MaskCommand;
    while CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).intersects(held) {
        if Instant::now() > patience {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let owned = text.to_owned();
    let Some((loan, key)) = on_main(app, move || (clipboard::lend(&owned), paste_key())) else { return false };
    let version = loan.version;
    if press_paste(key).is_none() {
        on_main(app, move || clipboard::give_back(version));
        return false;
    }

    // The app reads the clipboard in its own time. The next dictation does not have to wait for that.
    let (app, text) = (app.clone(), text.to_owned());
    let pasting = std::thread::spawn(move || {
        if clipboard::wait(&loan.read, PATIENCE) {
            on_main(&app, move || clipboard::give_back(version));
        } else if on_main(&app, move || clipboard::leave(version, &text)) == Some(true) {
            unread();
        }
    });
    *PASTING.lock().unwrap() = Some(pasting);
    true
}

/// Runs `act` on the main thread and waits for its result. None if Wren is closing.
fn on_main<T: Send + 'static>(app: &AppHandle, act: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = channel();
    app.run_on_main_thread(move || _ = sender.send(act())).ok()?;
    receiver.recv().ok()
}

/// The key that means V together with ⌘: it is elsewhere on some keyboard layouts, such as Dvorak. For the main thread
/// only, as macOS looks up layouts nowhere else.
fn paste_key() -> u16 {
    const V: u16 = 9;
    // The keys that type something. Asking a modifier key for its letter would be an error.
    let mut keys = 0..=50;
    let is_v = |key: &u16| {
        let letter = press(*key, true).and_then(|e| NSEvent::eventWithCGEvent(&e)).and_then(|e| e.characters());
        letter.is_some_and(|l| l.to_string() == "v")
    };
    keys.find(is_v).unwrap_or(V)
}

/// ⌘ and `key`, going down or up. The letter must not be set on the event: menus ignore a ⌘V that has one.
fn press(key: u16, down: bool) -> Option<CFRetained<CGEvent>> {
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    let event = CGEvent::new_keyboard_event(source.as_deref(), key, down)?;
    CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
    Some(event)
}

fn press_paste(key: u16) -> Option<()> {
    for down in [true, false] {
        let event = press(key, down)?;
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        std::thread::sleep(Duration::from_millis(15));
    }
    Some(())
}
