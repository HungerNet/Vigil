//! What Vigil uses of macOS' own libraries (AppKit, Core Graphics, User Notifications), through the runtime of Objective-C: the only module with
//! `unsafe` of these. A call is written as in Objective-C, and its types beside it, because nobody checks them.
#![allow(unsafe_code)]
// An object is never looked into here: only macOS does, and it knows null.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;

pub type Id = *mut c_void;
pub type Class = *mut c_void;
pub type Sel = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

// SAFETY: the documented functions of libobjc with their C signatures.
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_allocateClassPair(of: Class, name: *const c_char, extra: usize) -> Class;
    fn objc_registerClassPair(class: Class);
    fn class_addMethod(class: Class, name: Sel, code: *const c_void, types: *const c_char) -> bool;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

// SAFETY: the documented functions of Core Foundation and Core Graphics with their C signatures.
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: *const c_void, bytes: *const u8, n: isize) -> *const c_void;
    fn CFRelease(what: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *const c_void;
    fn CGDataProviderCreateWithCFData(data: *const c_void) -> *const c_void;
    fn CGImageCreate(
        w: usize,
        h: usize,
        bits: usize,
        bits_of_a_pixel: usize,
        bytes_of_a_row: usize,
        space: *const c_void,
        info: u32,
        provider: *const c_void,
        decode: *const f64,
        smooth: bool,
        intent: i32,
    ) -> *mut c_void;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}
#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {
    static _NSConcreteGlobalBlock: c_void;
}

pub fn class(name: &str) -> Id {
    let name = CString::new(name).unwrap_or_default();
    // SAFETY: a name that ends with a zero; an unknown one gives null.
    unsafe { objc_getClass(name.as_ptr()) }
}

pub fn selector(name: &str) -> Sel {
    let name = CString::new(name).unwrap_or_default();
    // SAFETY: a name that ends with a zero.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// The function that every message goes through; [`send!`] gives it the message's types.
pub fn sender() -> *const () {
    objc_msgSend as *const ()
}

/// `send!(object, "name:with:", Type = value, Type = value => Answer)`. To nothing (null) it does nothing and answers zero, as in Objective-C.
macro_rules! send {
    ($to:expr, $name:literal $(, $kind:ty = $value:expr)* => $answer:ty) => {{
        let to: $crate::sys::objc::Id = $to;
        let name = $crate::sys::objc::selector($name);
        // SAFETY: the types are those of the method's declaration in Apple's documentation, and the object is one of that class or null.
        #[allow(unsafe_code, clippy::unused_unit)]
        unsafe {
            let call: unsafe extern "C" fn($crate::sys::objc::Id, $crate::sys::objc::Sel $(, $kind)*) -> $answer =
                std::mem::transmute($crate::sys::objc::sender());
            call(to, name $(, $value)*)
        }
    }};
}
pub(crate) use send;

/// A message whose answer is a rectangle, for which one of the two processors has a way of its own.
pub fn rect_of(object: Id, name: &str) -> Rect {
    if object.is_null() {
        return Rect::default();
    }
    #[cfg(target_arch = "x86_64")]
    {
        let mut out = Rect::default();
        // SAFETY: a method without arguments that answers with an NSRect, which is written to `out`.
        unsafe {
            let call: unsafe extern "C" fn(*mut Rect, Id, Sel) = std::mem::transmute(objc_msgSend_stret as *const ());
            call(&mut out, object, selector(name));
        }
        out
    }
    #[cfg(not(target_arch = "x86_64"))]
    // SAFETY: a method without arguments that answers with an NSRect.
    unsafe {
        let call: unsafe extern "C" fn(Id, Sel) -> Rect = std::mem::transmute(sender());
        call(object, selector(name))
    }
}

/// An NSString.
pub fn string(text: &str) -> Id {
    let text = CString::new(text.replace('\0', "")).unwrap_or_default();
    send!(class("NSString"), "stringWithUTF8String:", *const c_char = text.as_ptr() => Id)
}

pub fn text_of(string: Id) -> String {
    let bytes = send!(string, "UTF8String" => *const c_char);
    if bytes.is_null() {
        return String::new();
    }
    // SAFETY: the string's own text, which ends with a zero and lives as long as the pool around this call.
    unsafe { CStr::from_ptr(bytes) }.to_string_lossy().into_owned()
}

/// What Objective-C hands out "for now" lives until this goes.
#[derive(Debug)]
pub struct Pool(*mut c_void);

impl Pool {
    pub fn new() -> Pool {
        // SAFETY: closed by `drop`, on the same thread.
        Pool(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Default for Pool {
    fn default() -> Pool {
        Pool::new()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: the pool that `new` opened; what was opened after it is closed already.
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

/// A CGImage of these pixels (rows from the top, red first). `clear`: the fourth byte says how much is seen, and the colours are multiplied with it.
#[derive(Debug)]
pub struct Image(pub Id);

impl Image {
    pub fn new(pixels: &[u8], (w, h): (usize, usize), clear: bool) -> Image {
        assert!(pixels.len() == w * h * 4);
        let info = if clear { 1 } else { 5 };
        // SAFETY: the bytes are copied; the picture keeps what it needs, and the rest is given back here.
        unsafe {
            let data = CFDataCreate(std::ptr::null(), pixels.as_ptr(), pixels.len() as isize);
            let provider = CGDataProviderCreateWithCFData(data);
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            let image = CGImageCreate(w, h, 8, 32, w * 4, space, info, provider, std::ptr::null(), false, 0);
            for part in [space, provider, data] {
                if !part.is_null() {
                    CFRelease(part);
                }
            }
            Image(image)
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: made by `new` and given back once.
            unsafe { CFRelease(self.0) };
        }
    }
}

// ── What macOS calls ─────────────────────────────────────────────────────────────────────────

/// What macOS has told Vigil's object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// A line of the menu was chosen, by its tag.
    Chosen(isize),
    /// The application was opened again.
    Opened,
    /// A notification was clicked.
    NoteClicked,
    /// Whether notifications may be shown.
    Notes(bool),
}

static TOLD: Mutex<Vec<Told>> = Mutex::new(Vec::new());

fn tell(what: Told) {
    TOLD.lock().unwrap_or_else(|e| e.into_inner()).push(what);
}

/// What was told since the last time.
pub fn told() -> Vec<Told> {
    std::mem::take(&mut *TOLD.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A "block" of Objective-C: code that is handed over as an object. This one has nothing of its own.
#[repr(C)]
struct Block {
    class: *const c_void,
    flags: i32,
    zero: i32,
    code: *const c_void,
    about: *const About,
}

#[repr(C)]
struct About {
    zero: usize,
    size: usize,
}

static ABOUT: About = About { zero: 0, size: size_of::<Block>() };

extern "C" fn notes_allowed(_: *const Block, yes: bool, _error: Id) {
    tell(Told::Notes(yes));
}

/// Asks whether notifications may be shown. The answer is told.
pub fn ask_for_notes(center: Id) {
    const GLOBAL: i32 = 1 << 28;
    let block = Block {
        class: &raw const _NSConcreteGlobalBlock,
        flags: GLOBAL,
        zero: 0,
        code: notes_allowed as *const c_void,
        about: &raw const ABOUT,
    };
    // It is never given back: nobody says when it was called.
    let block: *const Block = Box::leak(Box::new(block));
    // 4: messages on the screen; 2: a sound.
    send!(center, "requestAuthorizationWithOptions:completionHandler:", usize = 4, *const Block = block => ());
}

extern "C" fn chosen(_: Id, _: Sel, line: Id) {
    tell(Told::Chosen(send!(line, "tag" => isize)));
}

extern "C" fn opened(_: Id, _: Sel, _app: Id, _has_windows: bool) -> bool {
    tell(Told::Opened);
    false
}

extern "C" fn note_clicked(_: Id, _: Sel, _center: Id, _response: Id, done: *const Block) {
    tell(Told::NoteClicked);
    // SAFETY: macOS' own block without arguments, which has to be called once.
    unsafe {
        let code: extern "C" fn(*const Block) = std::mem::transmute((*done).code);
        code(done);
    }
}

extern "C" fn note_shown(_: Id, _: Sel, _center: Id, _note: Id, done: *const Block) {
    // SAFETY: macOS' own block, which takes how the notification is shown. 16 and 8: as a banner, and in the list.
    unsafe {
        let code: extern "C" fn(*const Block, usize) = std::mem::transmute((*done).code);
        code(done, 16 | 8);
    }
}

/// The object that macOS tells what the player does ([`told`]). Once.
pub fn listener() -> Id {
    let methods: [(&str, *const c_void, &CStr); 4] = [
        ("chosen:", chosen as *const c_void, c"v@:@"),
        ("applicationShouldHandleReopen:hasVisibleWindows:", opened as *const c_void, c"B@:@B"),
        (
            "userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:",
            note_clicked as *const c_void,
            c"v@:@@@?",
        ),
        (
            "userNotificationCenter:willPresentNotification:withCompletionHandler:",
            note_shown as *const c_void,
            c"v@:@@@?",
        ),
    ];
    // SAFETY: a new class with a name of its own; each function has the types that are named beside it.
    unsafe {
        let new = objc_allocateClassPair(class("NSObject"), c"VigilListener".as_ptr(), 0);
        if !new.is_null() {
            for (name, code, types) in methods {
                class_addMethod(new, selector(name), code, types.as_ptr());
            }
            objc_registerClassPair(new);
        }
    }
    send!(class("VigilListener"), "new" => Id)
}

/// The application's object. `visible`: with a place in the Dock.
pub fn application(visible: bool) -> Id {
    let app = send!(class("NSApplication"), "sharedApplication" => Id);
    send!(app, "setActivationPolicy:", isize = if visible { 0 } else { 1 } => bool);
    app
}

/// The next thing that happens, for which it waits `seconds`. Null: nothing did.
pub fn next_event(app: Id, seconds: f64) -> Id {
    let until = send!(class("NSDate"), "dateWithTimeIntervalSinceNow:", f64 = seconds => Id);
    let mode = string("kCFRunLoopDefaultMode");
    send!(app, "nextEventMatchingMask:untilDate:inMode:dequeue:", usize = usize::MAX, Id = until, Id = mode, bool = true => Id)
}
