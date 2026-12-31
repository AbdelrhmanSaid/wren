//! What macOS has to allow, and typing into other apps.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{NSApplication, NSEvent, NSPasteboard, NSPasteboardItem, NSPasteboardTypeString};
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use objc2_foundation::{NSArray, NSString};
use serde::Serialize;
use tauri::AppHandle;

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
    let on_main = |app: &AppHandle, act: fn(&NSApplication)| {
        _ = app.run_on_main_thread(move || {
            if let Some(main) = MainThreadMarker::new() {
                act(&NSApplication::sharedApplication(main));
            }
        });
    };
    // Hiding is what hands over to the previous app, but a hidden app cannot show the pill.
    on_main(app, |ns| ns.hide(None));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        on_main(&app, |ns| ns.unhideWithoutActivation());
    });
}

type Saved = Vec<Retained<NSPasteboardItem>>;

/// Replaces what is on the clipboard, and returns the clipboard's new version.
fn put(text: &str, passing: bool) -> isize {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let item = NSPasteboardItem::new();
    // SAFETY: a constant of the framework.
    item.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    if passing {
        // Clipboard managers leave out what is marked like this (nspasteboard.org).
        item.setString_forType(&NSString::from_str(""), &NSString::from_str("org.nspasteboard.TransientType"));
    }
    write(vec![item]);
    board.changeCount()
}

fn write(items: Saved) {
    let items: Vec<_> = items.into_iter().map(objc2::runtime::ProtocolObject::from_retained).collect();
    NSPasteboard::generalPasteboard().writeObjects(&NSArray::from_retained_slice(&items));
}

/// A copy of everything on the clipboard: the originals are gone once something else is put there.
fn save() -> Saved {
    let items = NSPasteboard::generalPasteboard().pasteboardItems();
    let copy = |item: Retained<NSPasteboardItem>| {
        let copy = NSPasteboardItem::new();
        for kind in item.types().iter() {
            if let Some(data) = item.dataForType(&kind) {
                copy.setData_forType(&data, &kind);
            }
        }
        copy
    };
    items.map(|items| items.to_vec().into_iter().map(copy).collect()).unwrap_or_default()
}

pub fn copy(app: &AppHandle, text: &str) {
    let text = text.to_owned();
    _ = app.run_on_main_thread(move || _ = put(&text, false));
}

/// Types `text` where the cursor is, by pasting it: that works in nearly every app, at any length and in any script.
/// The clipboard gets back what it had. Not for the main thread, as it waits.
pub fn type_text(app: &AppHandle, text: &str) -> Result<(), String> {
    let failed = || "The text could not be typed. It is in Wren's history.".to_string();

    // The shortcut may still be held down, and its keys would turn ⌘V into something else.
    let patience = Instant::now() + Duration::from_secs(2);
    let held = CGEventFlags::MaskShift | CGEventFlags::MaskControl | CGEventFlags::MaskAlternate | CGEventFlags::MaskCommand;
    while CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).intersects(held) {
        if Instant::now() > patience {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let (sender, receiver) = channel();
    let owned = text.to_owned();
    app.run_on_main_thread(move || {
        SAVED.with(|saved| *saved.borrow_mut() = save());
        _ = sender.send((put(&owned, true), paste_key()));
    })
    .map_err(|_| failed())?;
    let (version, key) = receiver.recv().map_err(|_| failed())?;

    let pasted = press_paste(key);
    // The app reads the clipboard in its own time.
    std::thread::sleep(Duration::from_millis(500));
    _ = app.run_on_main_thread(move || {
        let saved = SAVED.with(|saved| saved.take());
        // Unless someone copied something in the meantime.
        if NSPasteboard::generalPasteboard().changeCount() == version {
            NSPasteboard::generalPasteboard().clearContents();
            write(saved);
        }
    });
    pasted.ok_or_else(failed)
}

thread_local! {
    /// The clipboard's own content while ours is on it. Used on the main thread only.
    static SAVED: std::cell::RefCell<Saved> = const { std::cell::RefCell::new(Vec::new()) };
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
