//! What the web build remembers between visits: the desktop's settings type (`webcraft_ui::Prefs`, the same app id,
//! schema version and migrations) as the same TOML text, kept in the browser's `localStorage` for this origin under
//! [`KEY`]. Nothing is sent anywhere.
//!
//! The rules are `craft_settings::SettingsStore`'s: loading never fails (storage that is missing, blocked or unreadable
//! gives the defaults, quietly); text that is damaged, or from a newer build, gives the defaults and is left alone until
//! the person changes something (a newer build's text is never overwritten); changes are saved after a quiet moment, so a
//! drag is not a write per frame. A failed write is dropped quietly: the next change tries again.
//!
//! The browser's storage sits behind [`Storage`], so the tests run without a browser.

use craft_settings::document::{self, merge_into, render, set_schema_version};
use craft_settings::migrate::{self, Upgrade};
use craft_settings::{DocumentMut, Settings};

/// The `localStorage` key.
pub const KEY: &str = "webcraft:settings";

/// How long after the last change a save is attempted, in milliseconds (the desktop's 500 ms).
pub const DEBOUNCE_MS: f64 = 500.0;

/// A place that keeps one text per key, as `localStorage` does. An error is a storage that is blocked or full.
pub trait Storage {
    fn get(&self, key: &str) -> Result<Option<String>, ()>;
    fn set(&self, key: &str, text: &str) -> Result<(), ()>;
}

/// The settings, loaded once and saved after changes.
pub struct WebStore<T: Settings, S: Storage> {
    storage: S,
    doc: DocumentMut,
    value: T,
    /// The stored text is not ours to overwrite (from a newer build, or a migration failed).
    locked: bool,
    /// When the last unsaved change was made, in milliseconds on the caller's clock.
    changed_at: Option<f64>,
}

impl<T: Settings, S: Storage> WebStore<T, S> {
    /// Reads the settings. Never fails: whatever cannot be read gives the defaults.
    pub fn open(storage: S) -> Self {
        let mut store = Self { storage, doc: document::new_document(T::SCHEMA_VERSION), value: T::default(), locked: false, changed_at: None };
        let Ok(Some(text)) = store.storage.get(KEY) else {
            return store;
        };
        let Ok(mut doc) = document::parse(&text) else {
            return store;
        };
        match migrate::upgrade::<T>(&mut doc) {
            Ok(Upgrade::Current) => {}
            // Saved again, in the new form, with the next change.
            Ok(Upgrade::Migrated { .. }) => {}
            Ok(Upgrade::Newer { .. }) | Err(_) => {
                store.locked = true;
                return store;
            }
        }
        let (value, _errors) = document::deserialize_sections::<T>(&doc);
        store.value = value;
        store.doc = doc;
        store
    }

    /// The current settings.
    pub fn get(&self) -> &T {
        &self.value
    }

    /// Changes the settings and schedules a save, if the value changed.
    pub fn update(&mut self, now_ms: f64, f: impl FnOnce(&mut T)) -> bool {
        let mut next = self.value.clone();
        f(&mut next);
        if next == self.value {
            return false;
        }
        self.value = next;
        self.changed_at = Some(now_ms);
        true
    }

    /// Saves a pending change once the quiet moment has passed. Returns the milliseconds to wait before the next call,
    /// if a change is still waiting.
    pub fn tick(&mut self, now_ms: f64) -> Option<f64> {
        let changed = self.changed_at?;
        let due = changed + DEBOUNCE_MS;
        if now_ms < due {
            return Some(due - now_ms);
        }
        self.changed_at = None;
        self.save();
        None
    }

    fn save(&mut self) {
        if self.locked {
            return;
        }
        if merge_into(&mut self.doc, &self.value).is_err() {
            return;
        }
        set_schema_version(&mut self.doc, T::SCHEMA_VERSION);
        // Blocked or full storage: nothing to do but try again with the next change.
        let _ = self.storage.set(KEY, &render(&self.doc));
    }
}

/// `window.localStorage`, where the browser gives it out.
#[cfg(target_arch = "wasm32")]
pub struct Local(web_sys::Storage);

#[cfg(target_arch = "wasm32")]
impl Local {
    /// The storage, or `None` when the browser has none or blocks it.
    pub fn new() -> Option<Self> {
        web_sys::window()?.local_storage().ok().flatten().map(Local)
    }
}

#[cfg(target_arch = "wasm32")]
impl Storage for Local {
    fn get(&self, key: &str) -> Result<Option<String>, ()> {
        self.0.get_item(key).map_err(|_| ())
    }
    fn set(&self, key: &str, text: &str) -> Result<(), ()> {
        self.0.set_item(key, text).map_err(|_| ())
    }
}

/// What a browser with no usable storage keeps: nothing.
#[cfg(target_arch = "wasm32")]
pub struct Blocked;

#[cfg(target_arch = "wasm32")]
impl Storage for Blocked {
    fn get(&self, _: &str) -> Result<Option<String>, ()> {
        Err(())
    }
    fn set(&self, _: &str, _: &str) -> Result<(), ()> {
        Err(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    use craft_settings::MigrateError;
    use serde::{Deserialize, Serialize};
    use webcraft_ui::{AreaSizes, Prefs};

    use super::*;

    #[derive(Clone, Default)]
    struct Memory {
        map: Rc<RefCell<HashMap<String, String>>>,
        blocked: bool,
        writes: Rc<RefCell<u32>>,
    }

    impl Memory {
        fn with(text: &str) -> Self {
            let m = Memory::default();
            m.map.borrow_mut().insert(KEY.into(), text.into());
            m
        }
        fn text(&self) -> Option<String> {
            self.map.borrow().get(KEY).cloned()
        }
    }

    impl Storage for Memory {
        fn get(&self, key: &str) -> Result<Option<String>, ()> {
            if self.blocked { Err(()) } else { Ok(self.map.borrow().get(key).cloned()) }
        }
        fn set(&self, key: &str, text: &str) -> Result<(), ()> {
            if self.blocked {
                return Err(());
            }
            *self.writes.borrow_mut() += 1;
            self.map.borrow_mut().insert(key.into(), text.into());
            Ok(())
        }
    }

    fn sizes() -> AreaSizes {
        AreaSizes { left: 320.0, right: 300.0, bottom: 200.0 }
    }

    #[test]
    fn what_is_changed_is_kept_for_the_next_visit() {
        let memory = Memory::default();
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        assert_eq!(*store.get(), Prefs::default(), "nothing stored: the defaults");
        assert!(store.update(0.0, |p| {
            p.set_area_sizes(sizes());
            p.simple = true;
        }));
        assert_eq!(store.tick(100.0), Some(400.0), "not yet: the quiet moment has not passed");
        assert_eq!(memory.text(), None);
        assert_eq!(store.tick(500.0), None);
        let text = memory.text().unwrap_or_default();
        assert!(text.contains("schema_version = 1") && text.contains("simple = true"), "{text}");

        let again = WebStore::<Prefs, _>::open(memory);
        assert_eq!(again.get().area_sizes(), sizes());
        assert!(again.get().simple);
    }

    #[test]
    fn a_change_that_changes_nothing_writes_nothing() {
        let memory = Memory::default();
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        assert!(!store.update(0.0, |_| {}));
        assert_eq!(store.tick(10_000.0), None);
        assert_eq!(*memory.writes.borrow(), 0);
    }

    #[test]
    fn a_burst_of_changes_is_one_write() {
        let memory = Memory::default();
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        for i in 0..20 {
            store.update(f64::from(i) * 10.0, |p| p.left_width = Some(250.0 + f64::from(i) as f32));
            assert!(store.tick(f64::from(i) * 10.0).is_some());
        }
        assert_eq!(*memory.writes.borrow(), 0);
        assert_eq!(store.tick(190.0 + 500.0), None);
        assert_eq!(*memory.writes.borrow(), 1);
    }

    #[test]
    fn blocked_storage_gives_the_defaults_and_nothing_goes_wrong() {
        let memory = Memory { blocked: true, ..Memory::default() };
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        assert_eq!(*store.get(), Prefs::default());
        assert!(store.update(0.0, |p| p.simple = true), "it still works for this visit");
        assert_eq!(store.tick(1000.0), None);
        assert!(store.get().simple);
        assert_eq!(memory.text(), None);
    }

    #[test]
    fn a_damaged_value_gives_the_defaults_and_is_left_alone_until_something_changes() {
        let memory = Memory::with("this is [not toml");
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        assert_eq!(*store.get(), Prefs::default());
        assert_eq!(store.tick(10_000.0), None);
        assert_eq!(memory.text().as_deref(), Some("this is [not toml"), "loading and waiting don't overwrite it");
        store.update(0.0, |p| p.simple = true);
        store.tick(500.0);
        assert!(memory.text().unwrap_or_default().contains("simple = true"), "a change by the person replaces it");
    }

    #[test]
    fn a_section_that_is_wrong_falls_back_and_the_rest_is_kept() {
        let memory = Memory::with("schema_version = 1\nsimple = true\nleft_width = \"wide\"\n");
        let store = WebStore::<Prefs, _>::open(memory);
        assert!(store.get().simple);
        assert_eq!(store.get().left_width, None);
    }

    #[test]
    fn text_from_a_newer_build_is_never_overwritten() {
        let newer = "schema_version = 9\nsimple = true\n";
        let memory = Memory::with(newer);
        let mut store = WebStore::<Prefs, _>::open(memory.clone());
        assert_eq!(*store.get(), Prefs::default());
        store.update(0.0, |p| p.simple = false);
        store.tick(500.0);
        assert_eq!(memory.text().as_deref(), Some(newer));
    }

    #[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
    #[serde(default)]
    struct V2 {
        zoom: u32,
    }

    impl Settings for V2 {
        const APP_ID: &'static str = "webcraft";
        const SCHEMA_VERSION: u32 = 2;
        fn migrate(from: u32, doc: &mut DocumentMut) -> Result<(), MigrateError> {
            if from == 1 {
                // Version 1 called it `scale`.
                if let Some(old) = doc.remove("scale") {
                    doc.insert("zoom", old);
                }
                return Ok(());
            }
            Err(MigrateError::new(from, "no such step"))
        }
    }

    #[test]
    fn an_older_version_is_migrated_and_saved_in_the_new_form() {
        let memory = Memory::with("schema_version = 1\nscale = 150\n");
        let mut store = WebStore::<V2, _>::open(memory.clone());
        assert_eq!(store.get().zoom, 150);
        store.update(0.0, |v| v.zoom = 175);
        store.tick(500.0);
        let text = memory.text().unwrap_or_default();
        assert!(text.contains("schema_version = 2") && text.contains("zoom = 175") && !text.contains("scale"), "{text}");
    }

    #[test]
    fn the_web_and_the_desktop_share_one_settings_type() {
        assert_eq!(<Prefs as Settings>::APP_ID, "webcraft");
        assert_eq!(<Prefs as Settings>::SCHEMA_VERSION, 1);
    }
}
