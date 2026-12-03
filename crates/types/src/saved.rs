//! What the deploy wizard keeps in the browser's localStorage so a refresh does not lose the
//! user's progress. Only this browser ever sees it; nothing is stored on the server.
//!
//! Never in here: the host API token and the S3 access key and secret (they live in memory for
//! one request; a saved recipe has its two key lines emptied, see [`redact_recipe_keys`]). In here after a
//! deploy: the server's IP and the generated admin login, because the user needs them after a
//! refresh; the wizard offers to clear them once they are saved elsewhere.

use serde::{Deserialize, Serialize};

use crate::{CloudInitRecipe, DeployMode, JobStatus};

/// Bumped when the layout changes; older entries are then ignored.
pub const SAVED_VERSION: u32 = 1;

/// The step layout [`SavedWizard::new`] writes (see `SavedWizard::layout`).
pub const LAYOUT: u8 = 2;

/// The last wizard step.
pub const LAST_STEP: u8 = 5;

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
    /// The optional "Store files in an S3 bucket" step: whether it is on and where the bucket is.
    /// The access key and secret are never saved.
    #[serde(default)]
    pub s3_on: bool,
    #[serde(default)]
    pub s3_endpoint: String,
    #[serde(default)]
    pub s3_region: String,
    #[serde(default)]
    pub s3_bucket: String,
    /// 2 once the Storage step exists (it is step 4 and "Deploy & verify" moved to 5); entries
    /// saved before that have no value, and their step 4 meant "Deploy".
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
            s3_on: false,
            s3_endpoint: String::new(),
            s3_region: String::new(),
            s3_bucket: String::new(),
            layout: LAYOUT,
            phase: SavedPhase::Draft,
            login_saved: false,
        }
    }

    /// Parses a stored entry; `None` for garbage, another version or another id.
    pub fn parse(json: &str, id: &str) -> Option<Self> {
        let mut s: SavedWizard = serde_json::from_str(json).ok()?;
        if s.layout < LAYOUT {
            // Saved by a build without the Storage step: its step 4 is now step 5.
            if s.step == 4 {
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

/// The recipe's `.env` lines that hold the S3 access key and secret.
const S3_KEY_LINES: [&str; 2] = [
    "ARTCRAFT_S3_ACCESS_KEY_ID=",
    "ARTCRAFT_S3_SECRET_ACCESS_KEY=",
];

/// The recipe with the S3 access key and secret emptied. A recipe kept in this browser goes
/// through here, so the secret is never in localStorage.
pub fn redact_recipe_keys(yaml: &str) -> String {
    let mut out = String::with_capacity(yaml.len());
    for line in yaml.lines() {
        let t = line.trim_start();
        match S3_KEY_LINES.iter().find(|k| t.starts_with(**k)) {
            Some(key) => {
                out.push_str(&line[..line.len() - t.len()]);
                out.push_str(key);
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// The recipe as shown on screen: the S3 secret hidden (the copy button still copies the real
/// one), so it is not read over a shoulder or caught in a screenshot.
pub fn mask_recipe_secret(yaml: &str) -> String {
    const KEY: &str = "ARTCRAFT_S3_SECRET_ACCESS_KEY=";
    let mut out = String::with_capacity(yaml.len());
    for line in yaml.lines() {
        let t = line.trim_start();
        if t.starts_with(KEY) && t.len() > KEY.len() {
            out.push_str(&line[..line.len() - t.len()]);
            out.push_str(KEY);
            out.push_str("•••••••• (hidden here; Copy recipe has it)");
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// True for a recipe that stores files in S3 but has an empty access key or secret: one that came
/// back from this browser's saved copy.
pub fn recipe_lacks_s3_keys(yaml: &str) -> bool {
    let value = |key: &str| {
        yaml.lines()
            .map(str::trim_start)
            .find_map(|l| l.strip_prefix(key))
            .map(str::trim)
    };
    value("ARTCRAFT_STORAGE=") == Some("s3") && S3_KEY_LINES.iter().any(|k| value(k) == Some(""))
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
    fn a_run_saved_before_the_storage_step_moves_its_step() {
        let id = "0123456789abcdef";
        let old = format!(
            r#"{{"version":1,"id":"{id}","step":4,"mode":"drive","provider":"hetzner","phase":{{"phase":"draft"}}}}"#
        );
        let s = SavedWizard::parse(&old, id).unwrap();
        assert_eq!((s.step, s.layout, s.s3_on), (5, LAYOUT, false));
        // Steps 1 to 3 are the same as before.
        let old3 = old.replace("\"step\":4", "\"step\":3");
        assert_eq!(SavedWizard::parse(&old3, id).unwrap().step, 3);
        // A new entry's step 4 is the Storage step and stays.
        let mut n = SavedWizard::new(id);
        n.step = 4;
        let json = serde_json::to_string(&n).unwrap();
        assert_eq!(SavedWizard::parse(&json, id).unwrap().step, 4);
    }

    #[test]
    fn a_saved_recipe_loses_the_s3_keys() {
        let yaml = "  - content: |\n      ARTCRAFT_STORAGE=s3\n      ARTCRAFT_S3_BUCKET=b\n      ARTCRAFT_S3_ACCESS_KEY_ID=AKIA123\n      ARTCRAFT_S3_SECRET_ACCESS_KEY=Zk3cret\n      ARTCRAFT_S3_PROVIDER=\n";
        assert!(!recipe_lacks_s3_keys(yaml));
        let saved = redact_recipe_keys(yaml);
        assert!(
            !saved.contains("AKIA123") && !saved.contains("Zk3cret"),
            "{saved}"
        );
        assert!(saved.contains("      ARTCRAFT_S3_ACCESS_KEY_ID=\n"));
        assert!(saved.contains("ARTCRAFT_S3_BUCKET=b\n"));
        assert!(recipe_lacks_s3_keys(&saved));
        let shown = mask_recipe_secret(yaml);
        assert!(
            !shown.contains("Zk3cret")
                && shown.contains("AKIA123")
                && shown.contains("hidden here"),
            "{shown}"
        );
        assert!(!mask_recipe_secret(&saved).contains("hidden here"));
        // Local storage has no keys and nothing to warn about.
        assert!(!recipe_lacks_s3_keys(&redact_recipe_keys(
            "ARTCRAFT_STORAGE=local\nARTCRAFT_S3_SECRET_ACCESS_KEY=\n"
        )));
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
