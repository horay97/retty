#![expect(unsafe_code, reason = "a notification delegate is an Objective-C class with its own initializer")]

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationDefaultActionIdentifier,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use winit::event_loop::EventLoopProxy;

use crate::Wake;

struct Ivars {
    proxy: EventLoopProxy<Wake>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &DynBlock<dyn Fn()>,
        ) {
            if response.actionIdentifier().isEqualToString(unsafe { UNNotificationDefaultActionIdentifier }) {
                let id = response.notification().request().identifier().to_string();
                if let Some(key) = super::key(&id) {
                    let _ = self.ivars().proxy.send_event(Wake::Notified(key));
                }
            }
            handler.call(());
        }
    }
);

/// The user notification center, which only an app bundle may use.
pub(super) struct Backend {
    center: Retained<UNUserNotificationCenter>,
    _delegate: Retained<Delegate>,
}

impl Backend {
    pub(super) fn new(proxy: EventLoopProxy<Wake>) -> Option<Self> {
        let extension = NSBundle::mainBundle().bundleURL().pathExtension()?;
        if extension.to_string() != "app" {
            return None;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate: Retained<Delegate> = {
            let this = Delegate::alloc().set_ivars(Ivars { proxy });
            unsafe { msg_send![super(this), init] }
        };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Some(Self { center, _delegate: delegate })
    }

    pub(super) fn post(&self, id: &str, title: &str, body: &str, _urgency: u8, _clickable: bool) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(id), &content, None);
        let center = self.center.clone();
        let granted = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
            if granted.as_bool() {
                center.addNotificationRequest_withCompletionHandler(&request, None);
            }
        });
        self.center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &granted);
    }
}
