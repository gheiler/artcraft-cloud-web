//! What the deploy wizard keeps in the browser's localStorage so a refresh does not lose the
//! user's progress. Only this browser ever sees it; nothing is stored on the server.
//!
//! Never in here: the host API token (it lives in memory for one request). In here after a
//! deploy: the server's IP and the generated admin login, because the user needs them after a
//! refresh; the wizard offers to clear them once they are saved elsewhere.

use serde::{Deserialize, Serialize};

use crate::{CloudInitRecipe, DeployMode, JobStatus};

/// Bumped when the layout changes; older entries are then ignored.
pub const SAVED_VERSION: u32 = 1;

/// The step layout [`SavedWizard::new`] writes (see `SavedWizard::layout`).
pub const LAYOUT: u8 = 3;

/// The last wizard step.
pub const LAST_STEP: u8 = 4;

/// The footer text of a wizard step, e.g. "Step 1 of 4".
pub fn step_of(step: u8) -> String {
    format!("Step {step} of {LAST_STEP}")
}

/// Where a step's "← Back" goes: the step before it (step 1 has nowhere to go).
pub fn back_from(step: u8) -> u8 {
    step.saturating_sub(1).max(1)
}

/// localStorage key for one wizard run.
pub fn saved_key(id: &str) -> String {
    format!("acw:deploy:{id}")
}

/// localStorage key holding the id of the run still being filled in (not deployed yet).
pub const DRAFT_KEY: &str = "acw:draft";

/// Where the run is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum SavedPhase {
    /// Still choosing.
    Draft,
    /// The host is creating the server; poll `/api/deploy/{job_id}` again after a refresh.
    Running { job_id: String },
    /// The server exists: IP, address and the generated admin login.
    Up { job: JobStatus },
    /// A recipe to paste (hosts without one-click).
    Recipe { recipe: CloudInitRecipe },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SavedWizard {
    pub version: u32,
    pub id: String,
    pub step: u8,
    pub mode: DeployMode,
    pub provider: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub skip_domain: bool,
    #[serde(default)]
    pub email: String,
    /// A public key; not a secret.
    #[serde(default)]
    pub ssh_key: String,
    /// 3 since the Storage step was removed (its step 4 was "Storage" and "Deploy & verify" was
    /// 5); entries saved before that have no value, and their step 4 or 5 meant "Deploy".
    #[serde(default)]
    pub layout: u8,
    pub phase: SavedPhase,
    /// The user copied or downloaded the admin login, so clearing the saved copy is safe.
    #[serde(default)]
    pub login_saved: bool,
}

impl SavedWizard {
    pub fn new(id: &str) -> Self {
        SavedWizard {
            version: SAVED_VERSION,
            id: id.to_string(),
            step: 1,
            mode: DeployMode::Drive,
            provider: "hetzner".into(),
            domain: String::new(),
            skip_domain: false,
            email: String::new(),
            ssh_key: String::new(),
            layout: LAYOUT,
            phase: SavedPhase::Draft,
            login_saved: false,
        }
    }

    /// Parses a stored entry; `None` for garbage, another version or another id.
    pub fn parse(json: &str, id: &str) -> Option<Self> {
        let mut s: SavedWizard = serde_json::from_str(json).ok()?;
        if s.layout < LAYOUT {
            // Saved before the Storage step existed (layout 1: step 4 was "Deploy") or while it
            // existed (layout 2: step 4 was "Storage" and "Deploy" was 5): both end on "Deploy".
            if (4..=5).contains(&s.step) {
                s.step = LAST_STEP;
            }
            s.layout = LAYOUT;
        }
        (s.version == SAVED_VERSION && s.id == id && (1..=LAST_STEP).contains(&s.step)).then_some(s)
    }

    /// True once something was created or generated: the URL then carries the id.
    pub fn deployed(&self) -> bool {
        !matches!(self.phase, SavedPhase::Draft)
    }
}

/// 16 lowercase hex digits, the shape [`new_deploy_id`] makes.
pub fn valid_deploy_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A new id from two random numbers in [0, 1) (the browser's `Math.random`; the id only names a
/// localStorage entry, it is not a secret).
pub fn new_deploy_id(r1: f64, r2: f64) -> String {
    let part = |r: f64| ((r.clamp(0.0, 0.999_999_999) * 4_294_967_296.0) as u64) & 0xffff_ffff;
    format!("{:08x}{:08x}", part(r1), part(r2))
}

/// The `d` parameter of a query string (`?d=0123456789abcdef&x=1`), when it is a valid id.
pub fn deploy_id_from_query(search: &str) -> Option<String> {
    search
        .trim_start_matches('?')
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "d")
        .map(|(_, v)| v.to_string())
        .filter(|v| valid_deploy_id(v))
}

/// The login as a small text file the user can keep.
pub fn login_file(url: &str, user: &str, password: &str) -> String {
    format!(
        "artcraftCloud admin login (the website, not SSH)\n{url}\nuser: {user}\npassword: {password}\n\nAlso on the server in /root/artcraft-admin-password.txt.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects() {
        let id = new_deploy_id(0.25, 0.999);
        assert!(valid_deploy_id(&id), "{id}");
        assert_eq!(new_deploy_id(0.0, 0.0), "0000000000000000");
        assert!(valid_deploy_id(&new_deploy_id(1.0, -3.0)));
        let mut s = SavedWizard::new(&id);
        s.domain = "cloud.example.eu".into();
        s.step = 4;
        s.phase = SavedPhase::Up {
            job: JobStatus {
                job_id: "j1".into(),
                status: "installing".into(),
                detail: None,
                ip: Some("203.0.113.10".into()),
                url: Some("https://cloud.example.eu".into()),
                admin_user: Some("admin".into()),
                admin_password: Some("pw".into()),
            },
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(SavedWizard::parse(&json, &id), Some(s.clone()));
        assert!(s.deployed());
        assert!(!SavedWizard::new(&id).deployed());
        // Never a token field, whatever was typed.
        assert!(!json.contains("token"), "{json}");
        assert!(
            !json.contains("secret") && !json.contains("access_key"),
            "{json}"
        );
        // Another id, another version, a bad step or garbage: start fresh.
        assert_eq!(SavedWizard::parse(&json, "ffffffffffffffff"), None);
        assert_eq!(
            SavedWizard::parse(&json.replace("\"version\":1", "\"version\":9"), &id),
            None
        );
        assert_eq!(
            SavedWizard::parse(&json.replace("\"step\":4", "\"step\":9"), &id),
            None
        );
        assert_eq!(SavedWizard::parse("{not json", &id), None);
        // Unknown extra fields from a newer build are ignored.
        let extra = json.replacen('{', "{\"later\":true,", 1);
        assert!(SavedWizard::parse(&extra, &id).is_some());
    }

    #[test]
    fn a_saved_step_from_the_storage_step_era_lands_on_deploy() {
        let id = "0123456789abcdef";
        // Layout 2 entries know "Storage" as step 4 and "Deploy & verify" as step 5; both now
        // mean "Deploy & verify" (step 4).
        for old_step in [4, 5] {
            let old = format!(
                r#"{{"version":1,"id":"{id}","step":{old_step},"layout":2,"mode":"drive","provider":"hetzner","phase":{{"phase":"draft"}}}}"#
            );
            let s = SavedWizard::parse(&old, id).unwrap();
            assert_eq!((s.step, s.layout), (LAST_STEP, LAYOUT), "step {old_step}");
        }
        // Layout 1 (before Storage existed) had "Deploy" as step 4 too.
        let oldest = format!(
            r#"{{"version":1,"id":"{id}","step":4,"mode":"drive","provider":"hetzner","phase":{{"phase":"draft"}}}}"#
        );
        assert_eq!(SavedWizard::parse(&oldest, id).unwrap().step, LAST_STEP);
        // Steps 1 to 3 are the same in every layout.
        let old3 = oldest.replace("\"step\":4", "\"step\":3");
        assert_eq!(SavedWizard::parse(&old3, id).unwrap().step, 3);
        // No layout ever had a step past 5: those are garbage, not "Deploy".
        for bad in [6, 9] {
            let old = oldest.replace("\"step\":4", &format!("\"step\":{bad}"));
            assert_eq!(SavedWizard::parse(&old, id), None, "step {bad}");
        }
    }

    #[test]
    fn step_text_and_back() {
        assert_eq!(LAST_STEP, 4);
        assert_eq!(step_of(1), "Step 1 of 4");
        // "← Back" on the last step (Deploy) goes to step 3, never stays put.
        assert_eq!(back_from(LAST_STEP), 3);
        assert_eq!(back_from(2), 1);
        assert_eq!(back_from(1), 1);
    }

    #[test]
    fn ids_in_the_query_string() {
        assert_eq!(
            deploy_id_from_query("?d=0123456789abcdef").as_deref(),
            Some("0123456789abcdef")
        );
        assert_eq!(
            deploy_id_from_query("?x=1&d=0123456789abcdef").as_deref(),
            Some("0123456789abcdef")
        );
        for bad in [
            "",
            "?d=",
            "?d=XYZ",
            "?d=0123456789ABCDEF",
            "?d=0123456789abcdef0",
            "?e=0123456789abcdef",
        ] {
            assert_eq!(deploy_id_from_query(bad), None, "{bad}");
        }
        assert_eq!(saved_key("ab"), "acw:deploy:ab");
        assert!(login_file("https://x.eu", "admin", "pw").contains("password: pw"));
    }
}
