use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSButton, NSColor, NSControl, NSEvent, NSLayoutAttribute, NSLineBreakMode, NSResponder,
    NSTitlebarAccessoryViewController, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowButton,
    NSWindowOrderingMode, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use winit::window::WindowId;

use crate::Wake;
use crate::status::classic::{self, Button, Click, Event};

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RettyTabButton"]
    #[ivars = (WindowId, Cell<Click>)]
    struct TabButton;

    impl TabButton {
        #[unsafe(method(pressTab:))]
        fn press(&self, _sender: &AnyObject) {
            let (window, click) = self.ivars();
            super::send(Wake::TabBar(*window, Event::Click(click.get())));
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let (window, click) = self.ivars();
            if let Click::Select(id) = click.get() {
                if let Some(x) = self.position(event) {
                    super::send(Wake::TabBar(*window, Event::Press(id, x)));
                }
            } else {
                unsafe { msg_send![super(self), mouseDown: event] }
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            super::send(Wake::TabBar(self.ivars().0, Event::Drag(self.position(event))));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            super::send(Wake::TabBar(self.ivars().0, Event::Release(self.position(event))));
        }
    }
);

impl TabButton {
    fn position(&self, event: &NSEvent) -> Option<f64> {
        let view = unsafe { self.superview() }?;
        let point = view.convertPoint_fromView(event.locationInWindow(), None);
        let size = view.bounds().size;
        ((0.0..size.height).contains(&point.y) && (0.0..size.width).contains(&point.x)).then_some(point.x)
    }
}

#[derive(Default)]
struct Shown {
    buttons: RefCell<Vec<Button>>,
    controls: RefCell<Vec<Retained<TabButton>>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RettyTabStrip"]
    #[ivars = Shown]
    struct TabStrip;

    impl TabStrip {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.hover(Some(event.locationInWindow()));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.hover(Some(event.locationInWindow()));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.hover(None);
        }
    }
);

impl TabStrip {
    fn new(main: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(Shown::default());
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::default(),
                options,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&area);
        this
    }

    /// Shows the close button of the tab at `pointer`, in the window, alone.
    fn hover(&self, pointer: Option<NSPoint>) {
        let shown = self.ivars();
        let buttons = shown.buttons.borrow();
        let hovered = pointer.and_then(|pointer| {
            let point = self.convertPoint_fromView(pointer, None);
            let inside = (0.0..self.bounds().size.height).contains(&point.y) && point.x >= 0.0;
            if inside { classic::tab_at(&buttons, point.x) } else { None }
        });
        for (button, control) in buttons.iter().zip(shown.controls.borrow().iter()) {
            if let Click::Close(id) = button.click {
                control.setHidden(Some(id) != hovered);
            }
        }
    }
}

/// The tabs share one window and its title bar. In full screen, where the
/// title bar hides until the pointer reaches the top of the screen, they move
/// to an accessory below it that stays.
/// A tab alone leaves the title bar to the window's title.
/// Its views are kept and reused: the system keeps a little for every button
/// ever put in a window, even after the button is freed.
pub(crate) struct TabBar {
    view: Retained<TabStrip>,
    native: Retained<NSWindow>,
    window: WindowId,
    ink: Retained<NSColor>,
    marker: Retained<NSView>,
    backgrounds: RefCell<Vec<Retained<NSView>>>,
    accessory: Option<Retained<NSTitlebarAccessoryViewController>>,
}

impl TabBar {
    pub(super) fn new(
        window: WindowId,
        native: Retained<NSWindow>,
        titlebar: &NSView,
        light: bool,
        fullscreen: Option<&NSColor>,
    ) -> Self {
        let main = titlebar.mtm();
        let size = titlebar.bounds().size;
        let accessory = fullscreen.map(|color| {
            let view = NSView::initWithFrame(NSView::alloc(main), NSRect::new(NSPoint::ZERO, size));
            view.setWantsLayer(true);
            if let Some(layer) = view.layer() {
                layer.setBackgroundColor(Some(&color.CGColor()));
            }
            let accessory = NSTitlebarAccessoryViewController::new(main);
            accessory.setView(&view);
            accessory.setLayoutAttribute(NSLayoutAttribute::Bottom);
            accessory.setFullScreenMinHeight(size.height);
            accessory.setHidden(true);
            native.addTitlebarAccessoryViewController(&accessory);
            accessory
        });
        let shown = accessory.as_ref().map(|accessory| accessory.view());
        // Leave a draggable gap after the traffic lights.
        let left = match shown {
            Some(_) => 12.0,
            None => native.standardWindowButton(NSWindowButton::ZoomButton).map_or(78.0, |zoom| {
                let rect = titlebar.convertRect_fromView(zoom.bounds(), Some(&zoom));
                rect.origin.x + rect.size.width
            }) + 32.0,
        };
        let frame = NSRect::new(NSPoint::new(left, 0.0), NSSize::new((size.width - left - 12.0).max(0.0), size.height));
        let view = TabStrip::new(main, frame);
        view.setHidden(true);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        shown.as_deref().unwrap_or(titlebar).addSubview(&view);
        let ink = if light { NSColor::blackColor() } else { NSColor::whiteColor() };
        let marker = NSView::initWithFrame(NSView::alloc(main), NSRect::default());
        marker.setWantsLayer(true);
        if let Some(layer) = marker.layer() {
            layer.setBackgroundColor(Some(&ink.CGColor()));
        }
        Self { view, native, window, ink, marker, backgrounds: RefCell::default(), accessory }
    }

    pub(crate) fn width(&self) -> usize {
        self.view.bounds().size.width as usize
    }

    pub(crate) fn mark(&self, edge: Option<usize>) {
        self.marker.removeFromSuperview();
        if let Some(edge) = edge {
            let height = (self.view.bounds().size.height - 4.0).max(0.0);
            let x = edge.saturating_sub(1) as f64;
            self.marker.setFrame(NSRect::new(NSPoint::new(x, 2.0), NSSize::new(2.0, height)));
            self.view.addSubview(&self.marker);
        }
    }

    pub(crate) fn show(&self, buttons: &[Button]) {
        self.marker.removeFromSuperview();
        let alone = buttons.is_empty();
        self.view.setHidden(alone);
        if let Some(accessory) = &self.accessory {
            accessory.setHidden(alone);
        }
        let title = if alone { NSWindowTitleVisibility::Visible } else { NSWindowTitleVisibility::Hidden };
        self.native.setTitleVisibility(title);
        let main = self.view.mtm();
        let height = self.view.bounds().size.height;
        let h = (height - 4.0).clamp(0.0, 28.0);
        let frame = |x: usize, width: usize| {
            NSRect::new(NSPoint::new(x as f64, (height - h) / 2.0), NSSize::new(width as f64, h))
        };
        let mut backgrounds = self.backgrounds.borrow_mut();
        let mut controls = self.view.ivars().controls.borrow_mut();
        let active = |id| buttons.iter().any(|button| button.active && button.click == Click::Select(id));
        let mut shown = 0;
        for (id, span) in classic::spans(buttons) {
            if shown == backgrounds.len() {
                let background = NSView::initWithFrame(NSView::alloc(main), NSRect::default());
                background.setWantsLayer(true);
                if let Some(layer) = background.layer() {
                    layer.setCornerRadius(6.0);
                }
                self.view.addSubview_positioned_relativeTo(&background, NSWindowOrderingMode::Below, None);
                backgrounds.push(background);
            }
            let background = &backgrounds[shown];
            background.setFrame(frame(span.start, span.len().saturating_sub(2)));
            if let Some(layer) = background.layer() {
                let alpha = if active(id) { 0.17 } else { 0.045 };
                layer.setBackgroundColor(Some(&self.ink.colorWithAlphaComponent(alpha).CGColor()));
            }
            background.setHidden(false);
            shown += 1;
        }
        for background in &backgrounds[shown..] {
            background.setHidden(true);
        }
        for (i, button) in buttons.iter().enumerate() {
            if i == controls.len() {
                let this = TabButton::alloc(main).set_ivars((self.window, Cell::new(button.click)));
                let control: Retained<TabButton> = unsafe { msg_send![super(this), initWithFrame: NSRect::default()] };
                control.setBordered(false);
                control.setUsesSingleLineMode(true);
                control.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                unsafe {
                    control.setTarget(Some(&control));
                    control.setAction(Some(sel!(pressTab:)));
                }
                self.view.addSubview(&control);
                controls.push(control);
            }
            let control = &controls[i];
            control.ivars().1.set(button.click);
            control.setFrame(frame(button.span.start, button.span.len()));
            control.setTitle(&NSString::from_str(&button.label));
            let alpha = if button.active { 1.0 } else { 0.75 };
            control.setContentTintColor(Some(&self.ink.colorWithAlphaComponent(alpha)));
            let tip = match button.click {
                Click::New => "New Tab",
                Click::Close(_) => "Close Tab",
                Click::Select(_) | Click::Scroll(_) => &button.label,
            };
            control.setToolTip(Some(&NSString::from_str(tip)));
            control.setHidden(false);
        }
        for control in &controls[buttons.len()..] {
            control.setHidden(true);
        }
        drop(controls);
        self.view.ivars().buttons.replace(buttons.to_vec());
        self.view.hover(self.view.window().map(|window| window.mouseLocationOutsideOfEventStream()));
    }
}

impl Drop for TabBar {
    fn drop(&mut self) {
        self.view.removeFromSuperview();
        if let Some(accessory) = &self.accessory {
            accessory.removeFromParentViewController();
        }
    }
}
