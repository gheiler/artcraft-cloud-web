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
///
/// This rewrites lines; it is not a YAML parser. So it accepts only the line shapes it knows
/// (the ones the recipe uses) and returns `Err` on anything else, such as a block scalar outside
/// `write_files`, nested keys in an entry, `content: |+` or an entry that is already encoded,
/// instead of changing what the YAML means. `scripts/sync-cloud-init.sh` brings in new recipe
/// versions as they are; if one uses a new shape, the tests fail here before a deploy does.
pub fn compact(yaml: &str) -> Result<String, String> {
    let lines: Vec<&str> = yaml.lines().collect();
    if lines.first() != Some(&"#cloud-config") {
        return Err("the cloud-init recipe must start with #cloud-config".into());
    }
    let mut out = String::with_capacity(yaml.len() / 2);
    out.push_str("#cloud-config\n");
    let mut i = 1;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            // Safe to drop: no block scalar, where these would be content, is accepted below.
            i += 1;
            continue;
        }
        if line == "write_files:" {
            out.push_str("write_files:\n");
            i = compact_write_files(&lines, i + 1, &mut out)?;
            continue;
        }
        let known = if let Some(item) = line.strip_prefix("  - ") {
            plain_value(item)
        } else if !line.starts_with(' ') {
            key_value(line).is_some_and(|(_, v)| v.is_empty() || plain_value(v))
        } else {
            false
        };
        if !known {
            return Err(unrecognised(i, line));
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }
    Ok(out)
}

/// The entries of `write_files:` (from line `i`), each `  - key: value` then `    key: value`.
fn compact_write_files(lines: &[&str], mut i: usize, out: &mut String) -> Result<usize, String> {
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if !line.starts_with(' ') {
            break;
        }
        let Some(first) = line.strip_prefix("  - ") else {
            return Err(unrecognised(i, line));
        };
        i = compact_entry(lines, i, first, out)?;
    }
    Ok(i)
}

/// One `write_files` entry starting at line `start` (whose text after `  - ` is `first`);
/// returns the line after it.
fn compact_entry(
    lines: &[&str],
    start: usize,
    first: &str,
    out: &mut String,
) -> Result<usize, String> {
    let (mut at, mut text) = (start, first);
    let mut lead = "- ";
    let mut has_content = false;
    loop {
        let (key, value) = key_value(text).ok_or_else(|| unrecognised(at, lines[at]))?;
        let mut next = at + 1;
        match key {
            "encoding" => {
                return Err(format!(
                    "cloud-init line {}: this write_files entry is already encoded; compact() \
                     would encode it twice",
                    at + 1
                ))
            }
            "content" => {
                let strip_trailing_nl = match value {
                    "|" => false,
                    "|-" => true,
                    _ => return Err(unrecognised(at, lines[at])),
                };
                if has_content {
                    return Err(unrecognised(at, lines[at]));
                }
                has_content = true;
                let (body, after) = block_body(lines, at + 1)?;
                let mut raw = body.join("\n");
                if !strip_trailing_nl && !body.is_empty() {
                    raw.push('\n');
                }
                out.push_str(lead);
                out.push_str("encoding: gz+b64\n  content: ");
                out.push_str(&gzip_base64(raw.as_bytes())?);
                out.push('\n');
                next = after;
            }
            // An empty value would start nested keys (`source:` -> `uri:`).
            _ if value.is_empty() || !plain_value(value) => {
                return Err(unrecognised(at, lines[at]))
            }
            _ => {
                out.push_str(lead);
                out.push_str(text);
                out.push('\n');
            }
        }
        lead = "  ";
        while next < lines.len() && {
            let t = lines[next].trim();
            t.is_empty() || (t.starts_with('#') && lines[next].starts_with("    "))
        } {
            next += 1;
        }
        match lines.get(next).and_then(|l| l.strip_prefix("    ")) {
            Some(rest) if !rest.starts_with(' ') => (at, text) = (next, rest),
            Some(_) => return Err(unrecognised(next, lines[next])),
            None => return Ok(next),
        }
    }
}

/// The lines of a `content: |` block (6-space indent) from line `i`, unindented with trailing
/// empty lines removed, and the line after the block.
fn block_body<'a>(lines: &[&'a str], mut i: usize) -> Result<(Vec<&'a str>, usize), String> {
    let mut body: Vec<&str> = Vec::new();
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            // Spaces past the block's indent would be content; tabs are not indentation.
            if line.len() > 6 || line.contains('\t') {
                return Err(unrecognised(i, "a whitespace-only line inside a block"));
            }
            body.push("");
        } else if let Some(rest) = line.strip_prefix("      ") {
            if rest.starts_with(' ') && body.iter().all(|l| l.is_empty()) {
                // YAML takes the indent from the first line: more than 6 spaces keeps them all.
                return Err(unrecognised(i, line));
            }
            body.push(rest);
        } else {
            break;
        }
        i += 1;
    }
    while body.last() == Some(&"") {
        body.pop();
    }
    Ok((body, i))
}

/// `key: value` or `key:` with a plain YAML key; the value trimmed.
fn key_value(text: &str) -> Option<(&str, &str)> {
    let (key, value) = match text.split_once(": ") {
        Some((k, v)) => (k, v.trim()),
        None => (text.strip_suffix(':')?, ""),
    };
    let plain_key = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    (plain_key && !value.starts_with('#')).then_some((key, value))
}

/// A value that is complete on its line: not a block scalar, tag or comment, and any quote or
/// bracket it opens closes at the end of the line.
fn plain_value(value: &str) -> bool {
    let closes = |open: char, close: char| {
        !value.starts_with(open) || (value.len() >= 2 && value.ends_with(close))
    };
    !value.is_empty()
        && !value.starts_with(['|', '>', '!', '&', '*', '#'])
        && closes('"', '"')
        && closes('\'', '\'')
        && closes('[', ']')
        && closes('{', '}')
}

fn unrecognised(i: usize, line: &str) -> String {
    format!(
        "cloud-init line {}: compact() does not handle `{}`; teach it this shape (with a test) \
         or keep the recipe to the shapes it knows",
        i + 1,
        line.trim()
    )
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

    /// The compacted recipe means the same YAML: every key and list item as rendered, and each
    /// `write_files` entry's decoded content equal to the original block, for all 7 files.
    #[test]
    fn compact_keeps_the_parsed_yaml() {
        use flate2::read::GzDecoder;
        use serde_yaml::Value;
        use std::io::Read;

        for mail in [false, true] {
            let plain = render(&Settings {
                domain: Some("cloud.example.eu".into()),
                acme_email: Some("me@example.eu".into()),
                admin_password: Some(generate_password()),
                mail,
            })
            .unwrap();
            let want: Value = serde_yaml::from_str(&plain).unwrap();
            let mut got: Value = serde_yaml::from_str(&compact(&plain).unwrap()).unwrap();
            let files = got["write_files"].as_sequence_mut().unwrap();
            assert_eq!(files.len(), 7);
            for file in files {
                let file = file.as_mapping_mut().unwrap();
                let encoding = file.remove("encoding").unwrap();
                assert_eq!(encoding.as_str(), Some("gz+b64"));
                let gz = BASE64.decode(file["content"].as_str().unwrap()).unwrap();
                let mut text = String::new();
                GzDecoder::new(&gz[..]).read_to_string(&mut text).unwrap();
                file.insert("content".into(), text.into());
            }
            assert_eq!(got, want, "mail={mail}");
        }
    }

    #[test]
    fn compact_rejects_shapes_it_does_not_know() {
        let entry = |rest: &str| format!("#cloud-config\nwrite_files:\n  - path: /a\n{rest}");
        let cases = [
            ("keep-trailing block", entry("    content: |+\n      x\n\n")),
            ("folded block", entry("    content: >\n      x\n")),
            ("inline content", entry("    content: x\n")),
            (
                "nested keys",
                entry("    source:\n      uri: https://example.eu/a\n"),
            ),
            (
                "encoding before content",
                entry("    encoding: b64\n    content: |\n      eA==\n"),
            ),
            (
                "encoding after content",
                entry("    content: |\n      eA==\n    encoding: b64\n"),
            ),
            (
                "block indented deeper",
                entry("    content: |\n        x\n"),
            ),
            (
                "two contents",
                entry("    content: |\n      x\n    content: |\n      y\n"),
            ),
            (
                "comment inside a top-level block",
                "#cloud-config\nbootcmd: |\n  # kept\n  echo hi\n".into(),
            ),
            (
                "nested top-level mapping",
                "#cloud-config\napt:\n  sources:\n    x: y\n".into(),
            ),
            (
                "block in a list item",
                "#cloud-config\nruncmd:\n  - |\n    echo hi\n".into(),
            ),
            (
                "open quote",
                "#cloud-config\nfinal_message: \"a\n  b\"\n".into(),
            ),
            ("no #cloud-config header", "write_files: []\n".into()),
        ];
        for (name, yaml) in cases {
            assert!(compact(&yaml).is_err(), "{name} was accepted:\n{yaml}");
        }
        // The shapes it knows still work.
        let ok = entry("    permissions: \"0600\"\n    content: |-\n      # a line\n\n      x\n# gone\nruncmd:\n  - [bash, /a]\n");
        let out = compact(&ok).unwrap();
        assert!(out.starts_with("#cloud-config\nwrite_files:\n- path: /a\n  permissions: \"0600\"\n  encoding: gz+b64\n  content: "), "{out}");
        assert!(out.ends_with("runcmd:\n  - [bash, /a]\n"), "{out}");
    }
}
