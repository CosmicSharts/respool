//! What only a Mac does: files are opened from the Finder or dropped on the Dock, and Command Q ends a program without
//! asking its window.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

static FILES: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
static QUIT: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static CTX: OnceLock<egui::Context> = OnceLock::new();

extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: &AnyObject, urls: &NSArray<NSURL>) {
    let path = |u: Retained<NSURL>| -> Option<PathBuf> {
        // SAFETY: every address has a path, or none.
        let p: Option<Retained<NSString>> = unsafe { msg_send![&*u, path] };
        Some(p?.to_string().into())
    };
    FILES.lock().unwrap().extend(urls.iter().filter_map(path));
    wake();
}

extern "C-unwind" fn should_end(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
    if !BUSY.load(Relaxed) {
        return 1;
    }
    QUIT.store(true, Relaxed);
    wake();
    0
}

fn wake() {
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
}

/// The window library has a delegate of its own that knows nothing of these two, so it learns them here.
fn listen() {
    // SAFETY: both functions have the shape that the system calls them with, and the delegate lives as long as the program.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let d: Option<Retained<AnyObject>> = msg_send![&*app, delegate];
        let Some(d) = d else { return };
        let c = d.class() as *const AnyClass as *mut AnyClass;
        let f: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>) = open_urls;
        objc2::ffi::class_addMethod(c, sel!(application:openURLs:), std::mem::transmute::<_, Imp>(f), c"v@:@@".as_ptr());
        let f: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize = should_end;
        objc2::ffi::class_addMethod(c, sel!(applicationShouldTerminate:), std::mem::transmute::<_, Imp>(f), c"Q@:@".as_ptr());
        // What a delegate can do is looked up when it is set.
        let none: Option<&AnyObject> = None;
        let _: () = msg_send![&*app, setDelegate: none];
        let _: () = msg_send![&*app, setDelegate: &*d];
    }
}

/// Like `eframe::run_native`, but the program hears of files and of Command Q.
pub fn run(name: &str, o: eframe::NativeOptions, make: eframe::AppCreator<'static>) -> eframe::Result {
    let l = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    listen();
    let mut app = eframe::create_native(name, o, make, &l);
    Ok(l.run_app(&mut app)?)
}

/// What the system asked for since the last look: files, and whether to end. `busy` says whether it has to ask first.
pub fn asked(ctx: &egui::Context, busy: bool) -> (Vec<PathBuf>, bool) {
    CTX.get_or_init(|| ctx.clone());
    BUSY.store(busy, Relaxed);
    (std::mem::take(&mut *FILES.lock().unwrap()), QUIT.swap(false, Relaxed))
}
