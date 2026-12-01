//! Browser side of [`types::saved`]: localStorage and the `?d=<id>` in the address bar.
//! Every call is best effort: with storage blocked (private mode, quota) the wizard still works,
//! it just forgets on refresh.

use types::saved::{deploy_id_from_query, new_deploy_id, saved_key, SavedWizard, DRAFT_KEY};

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// How the page starts.
pub struct Boot {
    pub saved: SavedWizard,
    /// True when restored from storage.
    pub restored: bool,
    /// The address named a run this browser does not have.
    pub unknown: bool,
}

/// Restores the run named in `?d=<id>`, else the draft being filled in, else starts a new one.
pub fn boot() -> Boot {
    let search = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let named = search.contains("d=");
    if let Some(id) = deploy_id_from_query(&search) {
        if let Some(saved) = load(&id) {
            return Boot {
                saved,
                restored: true,
                unknown: false,
            };
        }
    }
    if named {
        set_url(None);
    }
    let draft = storage()
        .and_then(|s| s.get_item(DRAFT_KEY).ok().flatten())
        .and_then(|id| load(&id))
        .filter(|s| !s.deployed());
    match draft {
        Some(saved) => Boot {
            saved,
            restored: true,
            unknown: named,
        },
        None => {
            let id = new_deploy_id(js_sys::Math::random(), js_sys::Math::random());
            if let Some(s) = storage() {
                let _ = s.set_item(DRAFT_KEY, &id);
            }
            Boot {
                saved: SavedWizard::new(&id),
                restored: false,
                unknown: named,
            }
        }
    }
}

pub fn load(id: &str) -> Option<SavedWizard> {
    let json = storage()?.get_item(&saved_key(id)).ok().flatten()?;
    SavedWizard::parse(&json, id)
}

pub fn save(saved: &SavedWizard) {
    let (Some(s), Ok(json)) = (storage(), serde_json::to_string(saved)) else {
        return;
    };
    let _ = s.set_item(&saved_key(&saved.id), &json);
    if saved.deployed() {
        // From now on the address names this run; a plain /deploy starts a new one.
        if s.get_item(DRAFT_KEY).ok().flatten().as_deref() == Some(saved.id.as_str()) {
            let _ = s.remove_item(DRAFT_KEY);
        }
        set_url(Some(&saved.id));
    }
}

/// Forgets the run in this browser.
pub fn remove(id: &str) {
    if let Some(s) = storage() {
        let _ = s.remove_item(&saved_key(id));
        if s.get_item(DRAFT_KEY).ok().flatten().as_deref() == Some(id) {
            let _ = s.remove_item(DRAFT_KEY);
        }
    }
}

/// `/deploy?d=<id>` or plain `/deploy`, without adding a history entry.
pub fn set_url(id: Option<&str>) {
    let Some(w) = web_sys::window() else { return };
    let path = w.location().pathname().unwrap_or_else(|_| "/deploy".into());
    let url = match id {
        Some(id) => format!("{path}?d={id}"),
        None => path,
    };
    let current = format!(
        "{}{}",
        w.location().pathname().unwrap_or_default(),
        w.location().search().unwrap_or_default()
    );
    if current != url {
        if let Ok(h) = w.history() {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
        }
    }
}
