//! The macOS menu bar.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use muda::accelerator::{Key, KeyAccelerator, Modifiers, NamedKey as MenuKey};
use muda::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use retty_config::Keys;
use retty_model::{Action, Chord, ChordKey, NamedKey};
use winit::event_loop::EventLoopProxy;

use crate::Wake;
use crate::menus::MENUS;

/// The app's menus; each item runs its action and shows its shortcut.
pub(crate) struct MenuBar {
    _menu: Menu,
    items: Vec<(Action, MenuItem)>,
}

impl MenuBar {
    pub(crate) fn new(proxy: EventLoopProxy<Wake>, keys: &Keys) -> Self {
        let mut items = Vec::new();
        let mut item = |action: Action| {
            let item = MenuItem::with_id(format!("{action:?}"), action.label(), true, None);
            items.push((action, item.clone()));
            item
        };
        let separator = PredefinedMenuItem::separator;
        let app = Submenu::new("retty", true);
        let about = item(Action::About);
        let settings = item(Action::Settings);
        let quit = item(Action::Quit);
        let _ = app.append_items(&[
            &about,
            &separator(),
            &settings,
            &separator(),
            &PredefinedMenuItem::services(None),
            &separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &separator(),
            &quit,
        ]);
        let menu = Menu::new();
        let _ = menu.append(&app);
        for (title, entries) in MENUS {
            let submenu = Submenu::new(title, true);
            let children: Vec<Box<dyn IsMenuItem>> = entries
                .iter()
                .map(|entry| -> Box<dyn IsMenuItem> {
                    match entry {
                        Some(action) => Box::new(item(*action)),
                        None => Box::new(separator()),
                    }
                })
                .collect();
            let children: Vec<&dyn IsMenuItem> = children.iter().map(AsRef::as_ref).collect();
            let _ = submenu.append_items(&children);
            if title == "Help" {
                let window = Submenu::new("Window", true);
                let _ = window.append_items(&[
                    &PredefinedMenuItem::minimize(None),
                    &PredefinedMenuItem::maximize(None),
                    &separator(),
                    &PredefinedMenuItem::bring_all_to_front(None),
                ]);
                let _ = menu.append(&window);
                window.set_as_windows_menu_for_nsapp();
            }
            let _ = menu.append(&submenu);
        }
        menu.init_for_nsapp();
        let actions: HashMap<String, Action> =
            Action::ALL.iter().map(|action| (format!("{action:?}"), *action)).collect();
        let proxy = Mutex::new(proxy);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let (Some(&action), Ok(proxy)) = (actions.get(&event.id.0), proxy.lock()) {
                let _ = proxy.send_event(Wake::Menu(action));
            }
        })));
        let bar = Self { _menu: menu, items };
        bar.set_shortcuts(keys, true);
        bar
    }

    /// Shows each action's shortcut, and lets it run the item; with
    /// `active` false no key does, so they reach the focused window.
    pub(crate) fn set_shortcuts(&self, keys: &Keys, active: bool) {
        for (action, item) in &self.items {
            let chord = keys.shortcuts.get(action).and_then(|shortcut| shortcut.0);
            let _ = item.set_key_accelerator(chord.filter(|_| active).and_then(accelerator));
        }
    }
}

fn accelerator(chord: Chord) -> Option<KeyAccelerator> {
    let mut mods = Modifiers::empty();
    for (on, modifier) in [
        (chord.ctrl, Modifiers::CONTROL),
        (chord.alt, Modifiers::ALT),
        (chord.shift, Modifiers::SHIFT),
        (chord.super_key, Modifiers::META),
    ] {
        mods.set(modifier, on);
    }
    let key = match chord.key {
        ChordKey::Char(c) => Key::Character(c.to_string()),
        ChordKey::Function(n) => Key::Named(function(n)?),
        ChordKey::Named(named) => Key::Named(match named {
            NamedKey::Up => MenuKey::ArrowUp,
            NamedKey::Down => MenuKey::ArrowDown,
            NamedKey::Left => MenuKey::ArrowLeft,
            NamedKey::Right => MenuKey::ArrowRight,
            NamedKey::PageUp => MenuKey::PageUp,
            NamedKey::PageDown => MenuKey::PageDown,
            NamedKey::Home => MenuKey::Home,
            NamedKey::End => MenuKey::End,
            NamedKey::Insert => MenuKey::Insert,
            NamedKey::Delete => MenuKey::Delete,
            NamedKey::Backspace => MenuKey::Backspace,
            NamedKey::Tab => MenuKey::Tab,
            NamedKey::Enter => MenuKey::Enter,
            NamedKey::Escape => MenuKey::Escape,
            NamedKey::Space => return Some(KeyAccelerator::new(mods, Key::Character(" ".into()))),
        }),
    };
    Some(KeyAccelerator::new(mods, key))
}

fn function(n: u8) -> Option<MenuKey> {
    const KEYS: [MenuKey; 12] = [
        MenuKey::F1,
        MenuKey::F2,
        MenuKey::F3,
        MenuKey::F4,
        MenuKey::F5,
        MenuKey::F6,
        MenuKey::F7,
        MenuKey::F8,
        MenuKey::F9,
        MenuKey::F10,
        MenuKey::F11,
        MenuKey::F12,
    ];
    KEYS.get(usize::from(n).checked_sub(1)?).copied()
}
