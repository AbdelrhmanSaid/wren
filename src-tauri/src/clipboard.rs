//! Lending the clipboard to a piece of text, so that another app can paste it, and giving back what was there.
//!
//! The text is only promised to the clipboard. macOS asks for it when an app pastes, which is how Wren knows that it
//! arrived. All but `wait` is for the main thread only: that is the one macOS asks on.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardItemDataProvider, NSPasteboardType, NSPasteboardTypeString,
};
use objc2_foundation::{NSArray, NSString};

/// The old content does not come back sooner than this: some clipboard managers read before the app does.
const SHORTEST: Duration = Duration::from_millis(500);
/// Some apps read more than once for one paste.
const AFTER_READING: Duration = Duration::from_millis(250);

/// A text that is on the clipboard for a moment.
pub struct Loan {
    /// The clipboard's version with the text on it. It changes when someone copies something else.
    pub version: isize,
    /// Hears of it when an app reads the text.
    pub read: Receiver<()>,
}

struct Lent {
    before: Vec<Retained<NSPasteboardItem>>,
    /// The clipboard may not keep it alive.
    _promise: Retained<Promise>,
}

thread_local! {
    static LENT: RefCell<Option<Lent>> = const { RefCell::new(None) };
}

struct Promised {
    text: String,
    read: Sender<()>,
}

define_class!(
    // SAFETY: NSObject has no requirements for its subclasses, and `Promise` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Promised]
    struct Promise;

    unsafe impl NSObjectProtocol for Promise {}

    unsafe impl NSPasteboardItemDataProvider for Promise {
        #[unsafe(method(pasteboard:item:provideDataForType:))]
        fn provide(&self, _board: Option<&NSPasteboard>, item: &NSPasteboardItem, kind: &NSPasteboardType) {
            item.setString_forType(&NSString::from_str(&self.ivars().text), kind);
            _ = self.ivars().read.send(());
        }
    }
);

impl Promise {
    fn new(promised: Promised) -> Retained<Promise> {
        let this = Promise::alloc().set_ivars(promised);
        // SAFETY: the signature of NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}

/// Puts `text` on the clipboard to stay.
pub fn put(text: &str) {
    let item = NSPasteboardItem::new();
    // SAFETY: a constant of the framework.
    item.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    replace(vec![item]);
}

/// Puts `text` on the clipboard until `give_back` or `leave`.
pub fn lend(text: &str) -> Loan {
    let before = save();
    let (sender, read) = channel();
    let promise = Promise::new(Promised { text: text.into(), read: sender });
    let item = NSPasteboardItem::new();
    // SAFETY: a constant of the framework.
    let kinds = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]);
    item.setDataProvider_forTypes(ProtocolObject::from_ref(&*promise), &kinds);
    // Clipboard managers leave out what is marked like this (nspasteboard.org).
    item.setString_forType(&NSString::from_str(""), &NSString::from_str("org.nspasteboard.TransientType"));
    replace(vec![item]);
    LENT.with(|lent| *lent.borrow_mut() = Some(Lent { before, _promise: promise }));
    Loan { version: NSPasteboard::generalPasteboard().changeCount(), read }
}

/// Waits until an app has read the text and is done with it. False if none did in `patience`. Not for the main thread.
pub fn wait(read: &Receiver<()>, patience: Duration) -> bool {
    let started = Instant::now();
    if read.recv_timeout(patience).is_err() {
        return false;
    }
    std::thread::sleep(AFTER_READING.max(SHORTEST.saturating_sub(started.elapsed())));
    true
}

/// Restores what was on the clipboard, unless someone copied something in the meantime.
pub fn give_back(version: isize) {
    let lent = LENT.with(|lent| lent.borrow_mut().take());
    if let Some(lent) = lent.filter(|_| is_at(version)) {
        replace(lent.before);
    }
}

/// Lets `text` stay on the clipboard. False if someone copied something in the meantime: that stays, then.
pub fn leave(version: isize, text: &str) -> bool {
    let ours = is_at(version);
    if ours {
        put(text);
    }
    LENT.with(|lent| lent.borrow_mut().take());
    ours
}

fn is_at(version: isize) -> bool {
    NSPasteboard::generalPasteboard().changeCount() == version
}

fn replace(items: Vec<Retained<NSPasteboardItem>>) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let items: Vec<_> = items.into_iter().map(ProtocolObject::from_retained).collect();
    board.writeObjects(&NSArray::from_retained_slice(&items));
}

/// A copy of everything on the clipboard: the originals are gone once something else is put there.
fn save() -> Vec<Retained<NSPasteboardItem>> {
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
