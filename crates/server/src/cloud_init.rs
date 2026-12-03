//! Fills in artcraftCloud's cloud-init recipe.
//!
//! `templates/artcraft-cloud.yaml` is a copy of `deploy/cloud-init/artcraft-cloud.yaml` from
//! gheiler/artcraft-cloud, so one-click deploys, the pasted recipe and people who install by hand
//! all run the same script. Refresh it with `scripts/sync-cloud-init.sh`. The recipe keeps every
//! setting in an `.env` block; we only rewrite those `KEY=` lines, with values that were validated
//! (domain, email) or generated here (password), so nothing user-typed reaches the YAML as-is.

use types::{valid_domain, valid_email, DeployMode, S3Settings};

pub const TEMPLATE: &str = include_str!("../templates/artcraft-cloud.yaml");

/// What goes into the recipe's `.env`.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// `None` -> the recipe falls back to `<ip>.sslip.io`.
    pub domain: Option<String>,
    pub acme_email: Option<String>,
    /// `None` -> generated on the server at first boot.
    pub admin_password: Option<String>,
    pub mail: bool,
    /// Files in an S3 bucket instead of the server's disk. Needs a recipe that has the
    /// `ARTCRAFT_S3_*` lines.
    pub s3: Option<S3Settings>,
}

impl Settings {
    pub fn new(domain: Option<String>, email: &str, mode: DeployMode) -> Self {
        Settings {
            domain,
            acme_email: Some(email.trim().to_string()).filter(|e| !e.is_empty()),
            admin_password: None,
            mail: mode == DeployMode::DriveMail,
            s3: None,
        }
    }
}

/// Returns the recipe with `settings` filled in.
pub fn render(settings: &Settings) -> Result<String, String> {
    let domain = settings.domain.clone().unwrap_or_default();
    if !domain.is_empty() && !valid_domain(&domain) {
        return Err("invalid domain".into());
    }
    let email = settings.acme_email.clone().unwrap_or_default();
    if !email.is_empty() && !valid_email(&email) {
        return Err("invalid email".into());
    }
    let password = settings.admin_password.clone().unwrap_or_default();
    if !password.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("invalid password".into());
    }
    let mut values = vec![
        ("ARTCRAFT_DOMAIN", domain),
        ("ARTCRAFT_ACME_EMAIL", email),
        ("ARTCRAFT_ADMIN_PASSWORD", password),
        (
            "ARTCRAFT_MAIL",
            if settings.mail { "1" } else { "0" }.to_string(),
        ),
    ];
    if let Some(s3) = &settings.s3 {
        // The same checks the wizard makes; they keep anything but plain values out of the
        // recipe's `.env` (which the shell and Docker Compose both read).
        s3.validate()?;
        if !TEMPLATE.contains("ARTCRAFT_S3_ENDPOINT=") {
            return Err("Storing files in an S3 bucket is not in this recipe version yet.".into());
        }
        values.extend([
            ("ARTCRAFT_STORAGE", "s3".to_string()),
            ("ARTCRAFT_S3_ENDPOINT", s3.endpoint_clean()),
            ("ARTCRAFT_S3_REGION", s3.region.trim().to_string()),
            ("ARTCRAFT_S3_BUCKET", s3.bucket.trim().to_string()),
            (
                "ARTCRAFT_S3_ACCESS_KEY_ID",
                s3.access_key.trim().to_string(),
            ),
            (
                "ARTCRAFT_S3_SECRET_ACCESS_KEY",
                s3.secret_key.trim().to_string(),
            ),
        ]);
    }
    let mut seen = vec![false; values.len()];
    let mut out = String::with_capacity(TEMPLATE.len() + 128);
    for line in TEMPLATE.lines() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        let mut replaced = false;
        for (i, (key, value)) in values.iter().enumerate() {
            if !seen[i] && trimmed.starts_with(&format!("{key}=")) && indent.len() == 6 {
                out.push_str(&format!("{indent}{key}={value}\n"));
                seen[i] = true;
                replaced = true;
                break;
            }
        }
        if !replaced {
            out.push_str(line);
            out.push('\n');
        }
    }
    if seen.iter().any(|s| !s) {
        return Err("the cloud-init template is missing an .env key".into());
    }
    Ok(out)
}

/// A random 24-character alphanumeric password.
pub fn generate_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut out = String::with_capacity(24);
    while out.len() < 24 {
        let mut buf = [0u8; 32];
        getrandom::fill(&mut buf).expect("the OS random number generator works");
        for b in buf {
            // Rejection sampling keeps every character equally likely.
            if (b as usize) < 256 - 256 % ALPHABET.len() && out.len() < 24 {
                out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_line(yaml: &str, key: &str) -> String {
        yaml.lines()
            .find(|l| l.trim_start().starts_with(&format!("{key}=")))
            .unwrap()
            .trim()
            .to_string()
    }

    #[test]
    fn fills_the_env_block() {
        let yaml = render(&Settings {
            domain: Some("cloud.example.eu".into()),
            acme_email: Some("me@example.eu".into()),
            admin_password: Some("Abc123".into()),
            mail: true,
            s3: None,
        })
        .unwrap();
        assert!(yaml.starts_with("#cloud-config\n"));
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_DOMAIN"),
            "ARTCRAFT_DOMAIN=cloud.example.eu"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_ACME_EMAIL"),
            "ARTCRAFT_ACME_EMAIL=me@example.eu"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_ADMIN_PASSWORD"),
            "ARTCRAFT_ADMIN_PASSWORD=Abc123"
        );
        assert_eq!(env_line(&yaml, "ARTCRAFT_MAIL"), "ARTCRAFT_MAIL=1");
        // The comment block at the top documents the same keys; it must stay untouched.
        assert!(yaml.contains("#   ARTCRAFT_DOMAIN "));
    }

    #[test]
    fn s3_goes_into_the_env_block() {
        let s3 = S3Settings {
            endpoint: "https://fsn1.your-objectstorage.com/".into(),
            region: "fsn1".into(),
            bucket: "my-files".into(),
            access_key: "AKIAEXAMPLE0123".into(),
            secret_key: "Zk3cret+/=_.@-Value9".into(),
        };
        let yaml = render(&Settings {
            s3: Some(s3.clone()),
            ..Default::default()
        });
        // The vendored recipe may predate the S3 lines (scripts/cloud-init.ref): then the wizard
        // must refuse, never hand out a recipe that quietly keeps files on the disk.
        if !TEMPLATE.contains("ARTCRAFT_S3_ENDPOINT=") {
            assert!(yaml.unwrap_err().contains("not in this recipe version"));
            return;
        }
        let yaml = yaml.unwrap();
        assert_eq!(env_line(&yaml, "ARTCRAFT_STORAGE"), "ARTCRAFT_STORAGE=s3");
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_S3_ENDPOINT"),
            "ARTCRAFT_S3_ENDPOINT=https://fsn1.your-objectstorage.com"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_S3_REGION"),
            "ARTCRAFT_S3_REGION=fsn1"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_S3_BUCKET"),
            "ARTCRAFT_S3_BUCKET=my-files"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_S3_ACCESS_KEY_ID"),
            "ARTCRAFT_S3_ACCESS_KEY_ID=AKIAEXAMPLE0123"
        );
        assert_eq!(
            env_line(&yaml, "ARTCRAFT_S3_SECRET_ACCESS_KEY"),
            "ARTCRAFT_S3_SECRET_ACCESS_KEY=Zk3cret+/=_.@-Value9"
        );
        // Everything else in the recipe is as without S3, and the secret appears exactly once.
        let plain = render(&Settings::default()).unwrap();
        assert_eq!(yaml.lines().count(), plain.lines().count());
        assert_eq!(yaml.matches("Zk3cret").count(), 1);
        assert!(!plain.contains("Zk3cret"));
        // Without the S3 step the recipe keeps local storage.
        assert_eq!(
            env_line(&plain, "ARTCRAFT_STORAGE"),
            "ARTCRAFT_STORAGE=local"
        );
        // A value that is not plain is refused rather than written into the YAML.
        let mut bad = s3;
        bad.secret_key = "x\n      - runcmd".into();
        let err = render(&Settings {
            s3: Some(bad),
            ..Default::default()
        })
        .unwrap_err();
        assert!(!err.contains("runcmd"), "{err}");
    }

    #[test]
    fn empty_settings_keep_the_fallbacks() {
        let yaml = render(&Settings::default()).unwrap();
        assert_eq!(env_line(&yaml, "ARTCRAFT_DOMAIN"), "ARTCRAFT_DOMAIN=");
        assert_eq!(env_line(&yaml, "ARTCRAFT_MAIL"), "ARTCRAFT_MAIL=0");
    }

    #[test]
    fn refuses_values_that_could_break_the_yaml() {
        let bad = Settings {
            domain: Some("x.eu\n  - rm -rf /".into()),
            ..Default::default()
        };
        assert!(render(&bad).is_err());
        let bad = Settings {
            admin_password: Some("a b".into()),
            ..Default::default()
        };
        assert!(render(&bad).is_err());
    }

    #[test]
    fn passwords_are_long_and_alphanumeric() {
        let a = generate_password();
        assert_eq!(a.len(), 24);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, generate_password());
    }
}
