use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use winit::event_loop::EventLoopProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use crate::Wake;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const KEPT: usize = 256;

struct Post {
    id: String,
    title: String,
    body: String,
    urgency: u8,
    clickable: bool,
}

/// The desktop's notification service on the session bus, called from
/// threads so a slow service never holds up the window.
pub(super) struct Backend {
    posts: mpsc::Sender<Post>,
}

impl Backend {
    pub(super) fn new(proxy: EventLoopProxy<Wake>) -> Option<Self> {
        let connection = Connection::session().ok()?;
        let targets: Arc<Mutex<BTreeMap<u32, u64>>> = Arc::default();
        {
            let connection = connection.clone();
            let targets = Arc::clone(&targets);
            thread::spawn(move || {
                let Ok(service) = Proxy::new(&connection, SERVICE, PATH, SERVICE) else { return };
                let Ok(signals) = service.receive_signal("ActionInvoked") else { return };
                for message in signals {
                    let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else { continue };
                    let key = targets.lock().ok().and_then(|mut targets| targets.remove(&id));
                    if let (Some(key), "default") = (key, action.as_str()) {
                        let _ = proxy.send_event(Wake::Notified(key));
                    }
                }
            });
        }
        let (posts, received) = mpsc::channel::<Post>();
        thread::spawn(move || {
            for post in received {
                let actions: &[&str] = if post.clickable { &["default", "Show"] } else { &[] };
                let hints =
                    HashMap::from([("urgency", Value::U8(post.urgency)), ("desktop-entry", Value::from("retty"))]);
                let body = ("retty", 0u32, "retty", post.title.as_str(), escape(&post.body), actions, hints, -1i32);
                let Ok(reply) = connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "Notify", &body) else {
                    continue;
                };
                let (Ok(id), Some(key)) = (reply.body().deserialize::<u32>(), super::key(&post.id)) else { continue };
                if let Ok(mut targets) = targets.lock() {
                    if targets.len() >= KEPT {
                        targets.pop_first();
                    }
                    targets.insert(id, key);
                }
            }
        });
        Some(Self { posts })
    }

    pub(super) fn post(&self, id: &str, title: &str, body: &str, urgency: u8, clickable: bool) {
        let _ = self.posts.send(Post {
            id: id.to_owned(),
            title: title.to_owned(),
            body: body.to_owned(),
            urgency,
            clickable,
        });
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
