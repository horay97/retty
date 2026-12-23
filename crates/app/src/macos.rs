#![expect(unsafe_code, reason = "AppKit's delegate and services are Objective-C classes")]
//! What macOS asks of the app beyond its windows: quitting from the Dock or
//! at logout, a Dock click with every window minimized, the Dock menu, the service that
//! opens a window in a folder, folders opened with the app, waking from sleep, and the
//! title bar and blur of a window.

mod tabs;

pub(crate) use tabs::TabBar;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObject, NSObjectProtocol, Sel};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSColor, NSFont, NSFontAttributeName, NSMenu, NSMenuItem, NSPasteboard,
    NSPasteboardTypeFileURL, NSResponder, NSUpdateDynamicServices, NSView, NSWindow, NSWindowButton,
    NSWindowDidExitFullScreenNotification, NSWindowOrderingMode, NSWindowTitleVisibility, NSWorkspace,
    NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSArray, NSAttributedString, NSDictionary, NSNotificationCenter,
    NSNumber, NSPoint, NSRect, NSString, NSURL, NSUserDefaults,
};
use winit::event_loop::EventLoopProxy;

use crate::Wake;

static PROXY: OnceLock<Mutex<EventLoopProxy<Wake>>> = OnceLock::new();

/// Folders the app was opened with before its first window.
static LAUNCHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn send(wake: Wake) {
    if let Some(Ok(proxy)) = PROXY.get().map(Mutex::lock) {
        let _ = proxy.send_event(wake);
    }
}

type Terminate = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize;
type Reopen = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, Bool) -> Bool;
type DockMenu = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> *mut NSMenu;
type Action = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject);
type OpenUrls = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>);

const TERMINATE_CANCEL: usize = 0;
const TERMINATE_NOW: usize = 1;

/// Whether the Apple event asking to quit comes from a shutdown, restart or
/// logout.
fn session_ending() -> bool {
    let why = u32::from_be_bytes(*b"why?");
    let reason = NSAppleEventManager::sharedAppleEventManager()
        .currentAppleEvent()
        .and_then(|event| -> Option<Retained<NSAppleEventDescriptor>> {
            unsafe { msg_send![&*event, attributeDescriptorForKeyword: why] }
        })
        .map(|reason| reason.typeCodeValue());
    reason.is_some_and(|reason| [*b"shut", *b"rest", *b"rlgo"].map(u32::from_be_bytes).contains(&reason))
}

extern "C-unwind" fn should_terminate(_this: &AnyObject, _cmd: Sel, _sender: &AnyObject) -> usize {
    if session_ending() {
        return TERMINATE_NOW;
    }
    send(Wake::AskQuit(None));
    TERMINATE_CANCEL
}

extern "C-unwind" fn should_reopen(_this: &AnyObject, _cmd: Sel, _sender: &AnyObject, visible: Bool) -> Bool {
    if !visible.as_bool() {
        send(Wake::NewWindow(None));
    }
    Bool::YES
}

extern "C-unwind" fn dock_menu(_this: &AnyObject, _cmd: Sel, _sender: &AnyObject) -> *mut NSMenu {
    let Some(mtm) = MainThreadMarker::new() else { return std::ptr::null_mut() };
    let menu = NSMenu::new(mtm);
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str("New Window"),
            Some(sel!(newWindow:)),
            &NSString::new(),
        )
    };
    menu.addItem(&item);
    Retained::autorelease_return(menu)
}

extern "C-unwind" fn new_window(_this: &AnyObject, _cmd: Sel, _sender: &AnyObject) {
    send(Wake::NewWindow(None));
}

fn folder(path: &Path) -> PathBuf {
    if path.is_dir() { path } else { path.parent().unwrap_or(path) }.to_owned()
}

extern "C-unwind" fn open_urls(_this: &AnyObject, _cmd: Sel, _sender: &AnyObject, urls: &NSArray<NSURL>) {
    for url in urls {
        let Some(path) = url.path() else { continue };
        let folder = folder(Path::new(&path.to_string()));
        if PROXY.get().is_some() {
            send(Wake::NewWindow(Some(folder)));
        } else if let Ok(mut launched) = LAUNCHED.lock() {
            launched.push(folder);
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    struct Services;

    unsafe impl NSObjectProtocol for Services {}

    impl Services {
        #[unsafe(method(openRettyHere:userData:error:))]
        fn open_here(&self, pasteboard: &NSPasteboard, _data: Option<&NSString>, _error: *mut *mut NSString) {
            let url = pasteboard
                .stringForType(unsafe { NSPasteboardTypeFileURL })
                .and_then(|text| NSURL::URLWithString(&text));
            let Some(path) = url.as_ref().and_then(|url| url.path()) else { return };
            send(Wake::NewWindow(Some(folder(Path::new(&path.to_string())))));
        }
    }
);

/// Adds `method` to winit's application delegate, which leaves it out.
///
/// # Safety
/// `imp` must take the arguments and return the value `types` names.
unsafe fn add(class: &AnyClass, name: Sel, imp: Imp, types: &std::ffi::CStr) {
    let class = std::ptr::from_ref(class).cast_mut();
    unsafe { objc2::ffi::class_addMethod(class, name, imp, types.as_ptr()) };
}

/// Turns off `AppKit`'s window tabs, which would stack whole windows under a
/// second tab bar beside the app's own, and the full screen item it adds to
/// the View menu beside the app's; call before the event loop runs.
pub(crate) fn disable_window_extras() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    }
    let key = NSString::from_str("NSFullScreenMenuItemEverywhere");
    let off: Retained<AnyObject> = NSNumber::new_bool(false).into();
    let defaults = NSDictionary::from_retained_objects(&[&*key], &[off]);
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

/// Takes the folders `AppKit` asked the app to open while it launched, which
/// arrive before its first window; call [`accept_folders`] first.
pub(crate) fn launched_folders() -> Vec<PathBuf> {
    LAUNCHED.lock().map_or_else(|_| Vec::new(), |mut launched| std::mem::take(&mut *launched))
}

/// Lets `AppKit` hand the app folders, from `open`, the Dock or Finder's
/// Open With; call before the event loop runs, as the folders a launch opens
/// come before it finishes launching.
pub(crate) fn accept_folders() {
    if let Some(class) = AnyClass::get(c"WinitApplicationDelegate") {
        unsafe {
            let open = std::mem::transmute::<OpenUrls, Imp>(open_urls);
            add(class, sel!(application:openURLs:), open, c"v@:@@");
        }
    }
}

/// Answers `AppKit` for the app; call once the event loop runs.
pub(crate) fn install(proxy: EventLoopProxy<Wake>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if PROXY.set(Mutex::new(proxy)).is_err() {
        return;
    }
    if let Some(class) = AnyClass::get(c"WinitApplicationDelegate") {
        unsafe {
            let terminate = std::mem::transmute::<Terminate, Imp>(should_terminate);
            add(class, sel!(applicationShouldTerminate:), terminate, c"Q@:@");
            let reopen = std::mem::transmute::<Reopen, Imp>(should_reopen);
            add(class, sel!(applicationShouldHandleReopen:hasVisibleWindows:), reopen, c"B@:@B");
            add(class, sel!(applicationDockMenu:), std::mem::transmute::<DockMenu, Imp>(dock_menu), c"@@:@");
            add(class, sel!(newWindow:), std::mem::transmute::<Action, Imp>(new_window), c"v@:@");
        }
    }
    let services: Retained<Services> = unsafe { msg_send![Services::alloc(), init] };
    let app = NSApplication::sharedApplication(mtm);
    unsafe { app.setServicesProvider(Some(&services)) };
    std::mem::forget(services);
    NSUpdateDynamicServices();
    let woke = RcBlock::new(|_| send(Wake::Woke));
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let observer = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, None, &woke)
    };
    std::mem::forget(observer);
    // winit leaves a window fullscreen until after its last resize on the way out.
    let exited = RcBlock::new(|_| send(Wake::ExitedFullScreen));
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWindowDidExitFullScreenNotification),
            None,
            None,
            &exited,
        )
    };
    std::mem::forget(observer);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSDefaultConnectionForThread() -> *mut std::ffi::c_void;
    fn CGSSetWindowBackgroundBlurRadius(connection: *mut std::ffi::c_void, window: isize, radius: i32) -> i32;
}

const BLUR_RADIUS: i32 = 20;

/// Runs the title bar on from the screen in `color`, opaque even when the
/// window is translucent, which blurs what is behind the window.
pub(crate) fn style_window(
    window: &winit::window::Window,
    color: [f32; 3],
    translucent: bool,
    light: bool,
    tabs: bool,
) -> Option<TabBar> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let ns_window = view.window()?;
    ns_window.setOpaque(!translucent);
    let [red, green, blue] = color.map(f64::from);
    let solid = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0);
    let background = if translucent { NSColor::clearColor() } else { solid.clone() };
    ns_window.setBackgroundColor(Some(&background));
    let radius = if translucent { BLUR_RADIUS } else { 0 };
    unsafe { CGSSetWindowBackgroundBlurRadius(CGSDefaultConnectionForThread(), ns_window.windowNumber(), radius) };
    ns_window.setTitleVisibility(NSWindowTitleVisibility::Visible);
    let container = titlebar_container(&ns_window)?;
    color_titlebar(&ns_window, &container, &solid);
    if !tabs {
        return None;
    }
    let titlebar = find_view(&container, c"NSTitlebarView")?;
    Some(TabBar::new(window.id(), ns_window, &titlebar, light, window.fullscreen().is_some().then_some(&*solid)))
}

/// Toggles full screen once winit's event handler returns: from inside it,
/// winit holds back the resizes until the window has grown, and tabs added
/// then stay off the screen.
pub(crate) fn toggle_fullscreen(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let Some(ns_window) = view.window() else { return };
    let none = None::<&AnyObject>;
    let _: () = unsafe {
        msg_send![&ns_window, performSelector: sel!(toggleFullScreen:), withObject: none, afterDelay: 0.0_f64]
    };
}

/// Whether a force click looks up words, as the trackpad's settings ask.
pub(crate) fn force_click_looks_up() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str("com.apple.trackpad.forceClick"))
}

/// Shows the definition of `text`, as drawn in `font` at `size` points with
/// its baseline starting `at` points from the window's top left.
pub(crate) fn show_definition(window: &winit::window::Window, text: &str, font: &str, size: f64, at: (f64, f64)) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let font =
        NSFont::fontWithName_size(&NSString::from_str(font), size).or_else(|| NSFont::userFixedPitchFontOfSize(size));
    let attributes = font.map(|font| {
        let font: Retained<AnyObject> = font.into();
        NSDictionary::from_retained_objects(&[unsafe { NSFontAttributeName }], &[font])
    });
    let text = unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            attributes.as_deref(),
        )
    };
    let y = if view.isFlipped() { at.1 } else { view.bounds().size.height - at.1 };
    view.showDefinitionForAttributedString_atPoint(Some(&text), NSPoint::new(at.0, y));
}

/// Follow the window controls when `AppKit` moves the title bar into a
/// separate window in full screen.
fn titlebar_container(window: &NSWindow) -> Option<Retained<NSView>> {
    let class = AnyClass::get(c"NSTitlebarContainerView")?;
    let button = window.standardWindowButton(NSWindowButton::ZoomButton)?;
    let mut view = unsafe { button.superview() }?;
    while !view.isKindOfClass(class) {
        view = unsafe { view.superview() }?;
    }
    Some(view)
}

/// Keeps the title bar opaque over a translucent window.
fn color_titlebar(ns_window: &NSWindow, container: &NSView, color: &NSColor) {
    let main = ns_window.mtm();
    if objc2::available!(macos = 26.0) {
        let Some(titlebar) = find_view(container, c"NSTitlebarView") else { return };
        titlebar.setWantsLayer(true);
        if let Some(layer) = titlebar.layer() {
            layer.setBackgroundColor(Some(&color.CGColor()));
            if let Some(background) = find_view(container, c"NSTitlebarBackgroundView") {
                background.setHidden(true);
            }
        }
        return;
    }
    ns_window.setTitlebarAppearsTransparent(true);
    let fill = find_view(container, TITLEBAR_FILL).unwrap_or_else(|| {
        let fill: Retained<NSView> = TitlebarFill::new(main, container.bounds()).into_super();
        fill.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        fill.setWantsLayer(true);
        container.addSubview_positioned_relativeTo(&fill, NSWindowOrderingMode::Below, None);
        fill
    });
    if let Some(layer) = fill.layer() {
        layer.setBackgroundColor(Some(&color.CGColor()));
    }
}

const TITLEBAR_FILL: &std::ffi::CStr = c"RettyTitlebarFill";

define_class!(
    /// The color behind a title bar, which passes clicks on to the title bar.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RettyTitlebarFill"]
    struct TitlebarFill;

    impl TitlebarFill {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut AnyObject {
            std::ptr::null_mut()
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            true
        }
    }
);

impl TitlebarFill {
    fn new(main: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

/// The first view under `view` of the class `name`.
fn find_view(view: &NSView, name: &std::ffi::CStr) -> Option<Retained<NSView>> {
    let class = AnyClass::get(name)?;
    view.subviews()
        .into_iter()
        .find_map(|child| if child.isKindOfClass(class) { Some(child) } else { find_view(&child, name) })
}
