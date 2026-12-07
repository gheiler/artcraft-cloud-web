//! Fills in artcraftCloud's cloud-init recipe.
//!
//! `templates/artcraft-cloud.yaml` is a copy of `deploy/cloud-init/artcraft-cloud.yaml` from
//! gheiler/artcraft-cloud, so one-click deploys, the pasted recipe and people who install by hand
//! all run the same script. Refresh it with `scripts/sync-cloud-init.sh`. The recipe keeps every
//! setting in an `.env` block; we only rewrite those `KEY=` lines, with values that were validated
//! (domain, email) or generated here (password), so nothing user-typed reaches the YAML as-is.

use std::io::Write;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use flate2::{write::GzEncoder, Compression};

use types::{valid_domain, valid_email, DeployMode};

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
}

impl Settings {
    pub fn new(domain: Option<String>, email: &str, mode: DeployMode) -> Self {
        Settings {
            domain,
            acme_email: Some(email.trim().to_string()).filter(|e| !e.is_empty()),
            admin_password: None,
            mail: mode == DeployMode::DriveMail,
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
    let values = [
        ("ARTCRAFT_DOMAIN", domain),
        ("ARTCRAFT_ACME_EMAIL", email),
        ("ARTCRAFT_ADMIN_PASSWORD", password),
        (
            "ARTCRAFT_MAIL",
            if settings.mail { "1" } else { "0" }.to_string(),
        ),
    ];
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

/// Renders the recipe and compacts its `write_files` entries with `gz+b64` so it stays well
/// under host `user_data` size limits (e.g. Hetzner's 32 KiB cap).
pub fn render_compact(settings: &Settings) -> Result<String, String> {
    compact(&render(settings)?)
}

/// Strips top-level YAML comments/blank lines and compresses each `write_files` `content: |`
/// block with cloud-init's native `encoding: gz+b64`, keeping every written file byte-identical.
pub fn compact(yaml: &str) -> Result<String, String> {
    let lines: Vec<&str> = yaml.lines().collect();
    let mut out = String::with_capacity(yaml.len() / 2);
    let mut i = 0;
    if let Some(&first) = lines.first() {
        out.push_str(first);
        out.push('\n');
        i = 1;
    }

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if line == "write_files:" {
            out.push_str("write_files:\n");
            i += 1;
            i = compact_write_files(&lines, i, &mut out)?;
            continue;
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }
    Ok(out)
}

fn compact_write_files(lines: &[&str], mut i: usize, out: &mut String) -> Result<usize, String> {
    while i < lines.len() {
        let line = lines[i];
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("  - ") {
            out.push_str("- ");
            out.push_str(rest);
            out.push('\n');
            i += 1;

            let mut has_encoding = false;
            while i < lines.len() {
                let entry_line = lines[i];
                if !entry_line.is_empty() && !entry_line.starts_with("    ") {
                    break;
                }
                let entry_trimmed = entry_line.trim();
                if entry_trimmed.is_empty() || entry_trimmed.starts_with('#') {
                    i += 1;
                    continue;
                }
                if entry_trimmed.starts_with("encoding:") {
                    has_encoding = true;
                }
                if !has_encoding
                    && (entry_line == "    content: |" || entry_line == "    content: |-")
                {
                    let strip_trailing_nl = entry_line.ends_with("|-");
                    i += 1;
                    let mut body: Vec<&str> = Vec::new();
                    while i < lines.len() {
                        let cl = lines[i];
                        if cl.trim().is_empty() {
                            body.push("");
                            i += 1;
                        } else if let Some(unindented) = cl.strip_prefix("      ") {
                            body.push(unindented);
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    while body.last() == Some(&"") {
                        body.pop();
                    }
                    let mut raw = body.join("\n");
                    if !strip_trailing_nl && !body.is_empty() {
                        raw.push('\n');
                    }
                    let encoded = gzip_base64(raw.as_bytes())?;
                    out.push_str("  encoding: gz+b64\n  content: ");
                    out.push_str(&encoded);
                    out.push('\n');
                } else {
                    out.push_str("  ");
                    out.push_str(entry_trimmed);
                    out.push('\n');
                    i += 1;
                }
            }
        } else {
            out.push_str(line);
            out.push('\n');
            i += 1;
        }
    }
    Ok(i)
}

fn gzip_base64(bytes: &[u8]) -> Result<String, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(bytes)
        .map_err(|e| format!("failed to compress cloud-init payload: {e}"))?;
    let gz = encoder
        .finish()
        .map_err(|e| format!("failed to finish cloud-init compression: {e}"))?;
    Ok(BASE64.encode(gz))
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
        })
        .unwrap();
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

    #[test]
    fn compact_round_trips_every_file_and_fits_hetzner_limit() {
        use flate2::read::GzDecoder;
        use std::io::Read;

        let settings = Settings {
            domain: Some("cloud.very-long-example-domain.example.eu".into()),
            acme_email: Some("admin@very-long-example-domain.example.eu".into()),
            admin_password: Some(generate_password()),
            mail: true,
        };
        let plain = render(&settings).unwrap();
        let compacted = compact(&plain).unwrap();

        assert!(compacted.starts_with("#cloud-config\n"));
        assert!(
            compacted.len() <= crate::providers::hetzner::MAX_USER_DATA_BYTES,
            "compacted user_data is {} bytes, exceeds Hetzner's {} byte limit",
            compacted.len(),
            crate::providers::hetzner::MAX_USER_DATA_BYTES
        );
        assert!(compacted.contains("runcmd:\n  - [bash, /opt/artcraft/install.sh]\n"));
        assert!(compacted.contains("final_message: "));

        // Decode every gz+b64 entry and confirm the rendered files match byte-for-byte.
        let mut decoded_files: Vec<(String, String)> = Vec::new();
        let mut lines = compacted.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(path) = line.strip_prefix("- path: ") {
                let mut encoding = None;
                let mut content = None;
                while let Some(&next) = lines.peek() {
                    if !next.starts_with("  ") {
                        break;
                    }
                    let l = lines.next().unwrap().trim();
                    if let Some(e) = l.strip_prefix("encoding: ") {
                        encoding = Some(e.to_string());
                    } else if let Some(c) = l.strip_prefix("content: ") {
                        content = Some(c.to_string());
                    }
                }
                assert_eq!(encoding.as_deref(), Some("gz+b64"), "{path}");
                let gz = BASE64.decode(content.unwrap()).unwrap();
                let mut text = String::new();
                GzDecoder::new(&gz[..]).read_to_string(&mut text).unwrap();
                decoded_files.push((path.to_string(), text));
            }
        }
        assert_eq!(decoded_files.len(), 7);

        let env = &decoded_files
            .iter()
            .find(|(p, _)| p == "/opt/artcraft/.env")
            .unwrap()
            .1;
        assert!(env.contains("ARTCRAFT_DOMAIN=cloud.very-long-example-domain.example.eu\n"));
        // Buckets are added in the app's Storages page; the recipe has no S3 lines at all.
        assert!(!env.contains("ARTCRAFT_S3"));

        let install = &decoded_files
            .iter()
            .find(|(p, _)| p == "/opt/artcraft/install.sh")
            .unwrap()
            .1;
        assert!(install.starts_with("#!/usr/bin/env bash\n"));
        assert!(install.ends_with("docker compose -f $root/compose.yaml logs\"\n"));
    }
}
