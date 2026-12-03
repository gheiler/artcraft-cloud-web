//! Types shared by the marketing server and the WASM wizard.

pub mod saved;

use serde::{Deserialize, Serialize};

/// What the user wants to run on their server.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeployMode {
    /// Drive + the 10 Craft apps. Needs ~1 GB RAM / 20 GB disk.
    Drive,
    /// Drive + Craft apps + Stalwart mail/calendar. Needs ~2 GB RAM / 40 GB disk.
    DriveMail,
}

impl DeployMode {
    pub fn label(self) -> &'static str {
        match self {
            DeployMode::Drive => "Drive only",
            DeployMode::DriveMail => "Drive + Mail",
        }
    }

    pub fn ram(self) -> &'static str {
        match self {
            DeployMode::Drive => "1 GB",
            DeployMode::DriveMail => "2 GB",
        }
    }

    pub fn disk(self) -> &'static str {
        match self {
            DeployMode::Drive => "20 GB",
            DeployMode::DriveMail => "40 GB",
        }
    }

    pub fn price_note(self) -> &'static str {
        match self {
            DeployMode::Drive => "€3–5 / month",
            DeployMode::DriveMail => "€5–7 / month",
        }
    }
}

/// How much we can automate for a given provider.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// We call the provider's API with the user's token and boot the server.
    Api,
    /// The user orders in the provider's panel, then pastes our recipe.
    Guided,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Api => "1-click",
            Tier::Guided => "Guided",
        }
    }
}

/// Port 25 (outbound mail) policy, as documented by each provider.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Port25 {
    /// Open, or unblocked after a simple support ticket.
    Ticket,
    /// Blocked for a cooling-off period or until the account is paid up.
    Blocked,
    /// Frequently throttled on shared ranges; relay recommended.
    Restricted,
    /// A self-serve toggle in the provider's control panel.
    Toggle,
    /// Not stated in our notes — verify with the provider.
    Unknown,
}

impl Port25 {
    pub fn label(self) -> &'static str {
        match self {
            Port25::Ticket => "Ticket to open",
            Port25::Blocked => "Blocked at first",
            Port25::Restricted => "Restricted",
            Port25::Toggle => "Panel toggle",
            Port25::Unknown => "Check policy",
        }
    }

    pub fn bad(self) -> bool {
        matches!(self, Port25::Blocked | Port25::Restricted | Port25::Unknown)
    }
}

/// One European VPS provider we support.
#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct Host {
    pub id: &'static str,
    pub name: &'static str,
    pub country: &'static str,
    pub datacenters: &'static str,
    pub price_from: &'static str,
    pub specs: &'static str,
    pub tier: Tier,
    pub port25: Port25,
    pub integration: &'static str,
    pub mail_note: &'static str,
    pub url: &'static str,
}

impl Host {
    /// True when `/api/deploy` can create the server with an API token today. The other API
    /// hosts get the same recipe to paste until their client lands.
    pub fn one_click(&self) -> bool {
        self.tier == Tier::Api && self.id == "hetzner"
    }

    /// "1-click", "Recipe · 1-click soon" or "Guided recipe".
    pub fn setup_label(&self) -> &'static str {
        if self.one_click() {
            "1-click"
        } else if self.tier == Tier::Api {
            "Recipe · 1-click soon"
        } else {
            "Guided recipe"
        }
    }
}

/// The v1 line-up. Hostkey is deliberately excluded (see plan.md).
pub const HOSTS: [Host; 7] = [
    Host {
        id: "hetzner",
        name: "Hetzner Cloud",
        country: "Germany",
        datacenters: "Nuremberg, Falkenstein · Helsinki",
        price_from: "€5.49",
        specs: "2 vCPU · 4 GB · 40 GB NVMe",
        tier: Tier::Api,
        port25: Port25::Blocked,
        integration: "One project token, cloud-init, PTR via API",
        mail_note: "Port 25 opens after 30 days and one paid invoice — pair with a relay or wait.",
        url: "https://www.hetzner.com/cloud",
    },
    Host {
        id: "upcloud",
        name: "UpCloud",
        country: "Finland",
        datacenters: "Helsinki · Frankfurt, Amsterdam, Warsaw, Madrid, Stockholm",
        price_from: "€3.00",
        specs: "1 vCPU · 1 GB · 25 GB",
        tier: Tier::Api,
        port25: Port25::Unknown,
        integration: "REST API, cloud-init, clean developer plans",
        mail_note: "Cheapest API option for Drive-only. Confirm outbound mail policy before enabling Mail.",
        url: "https://upcloud.com/pricing/",
    },
    Host {
        id: "scaleway",
        name: "Scaleway",
        country: "France",
        datacenters: "Paris · Amsterdam, Warsaw, Milan",
        price_from: "€4.99",
        specs: "Dedibox VPS · 2 vCPU · 2 GB · 40 GB",
        tier: Tier::Api,
        port25: Port25::Unknown,
        integration: "OpenAPI, cloud-init, security groups",
        mail_note: "Scaleway Transactional Email in Paris makes a tidy EU outbound relay.",
        url: "https://www.scaleway.com/en/pricing/",
    },
    Host {
        id: "contabo",
        name: "Contabo",
        country: "Germany",
        datacenters: "Munich, Nuremberg · plus EU regions",
        price_from: "€4.99",
        specs: "4 vCPU · 8 GB · 200 GB SSD",
        tier: Tier::Api,
        port25: Port25::Restricted,
        integration: "OAuth2 REST API — four credential fields",
        mail_note: "Shared IP ranges struggle with blocklists. Use an EU relay or expect deliverability work.",
        url: "https://contabo.com/en/vps/",
    },
    Host {
        id: "alphavps",
        name: "AlphaVPS",
        country: "Bulgaria",
        datacenters: "Sofia · plus DE and EU locations",
        price_from: "€2.54",
        specs: "Cloud VPS · 1 vCPU · 1 GB · 20 GB",
        tier: Tier::Guided,
        port25: Port25::Ticket,
        integration: "Order in the VirtFusion panel, paste our recipe",
        mail_note: "Port 25 blocked by default; a support ticket unlocks personal-volume mail.",
        url: "https://alphavps.com/clients/store/cheap-cloud-vps",
    },
    Host {
        id: "euronodes",
        name: "EuroNodes",
        country: "Cyprus (EU)",
        datacenters: "Lisbon · Prague",
        price_from: "€1.99",
        specs: "Hourly VPS · 1 vCPU · 1 GB · 20 GB",
        tier: Tier::Guided,
        port25: Port25::Ticket,
        integration: "Panel “Recipes” cloud-init box, automatic initial PTR",
        mail_note: "Port 25 closed by default; ticket unlocks personal low-volume mail.",
        url: "https://euronodes.com",
    },
    Host {
        id: "netcup",
        name: "Netcup",
        country: "Germany",
        datacenters: "Nuremberg · Vienna",
        price_from: "value tier",
        specs: "G11 / G12 VPS · generous RAM per euro",
        tier: Tier::Guided,
        port25: Port25::Toggle,
        integration: "cloud-init on G11/G12, mail toggle in the SCP panel",
        mail_note: "Mail block is a self-serve toggle — no 30-day wait.",
        url: "https://www.netcup.com/en/server/vps",
    },
];

/// One entry of the signed app registry (`registry/apps.json`).
#[derive(Deserialize, Debug, Clone)]
pub struct RegistryApp {
    pub id: String,
    pub title: String,
    pub publisher: String,
    pub blurb: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub recommended: String,
}

impl RegistryApp {
    /// `/assets/icons/wordcraft.png`
    pub fn icon_path(&self) -> String {
        format!("/assets/icons/{}.png", self.id)
    }

    pub fn extension_list(&self) -> String {
        if self.extensions.is_empty() {
            "no file types".to_string()
        } else {
            self.extensions
                .iter()
                .map(|e| format!(".{e}"))
                .collect::<Vec<_>>()
                .join("  ")
        }
    }
}

/// The registry file as shipped in the drive image.
#[derive(Deserialize, Debug, Clone)]
pub struct Registry {
    pub serial: u64,
    pub apps: Vec<RegistryApp>,
}

impl Registry {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// The wizard's form, posted to `/api/deploy` (one-click) or `/api/cloud-init` (recipe only).
#[derive(Serialize, Deserialize, Clone)]
pub struct DeployRequest {
    pub provider: String,
    pub mode: DeployMode,
    /// `cloud.example.eu`. Ignored when `skip_domain` is set.
    #[serde(default)]
    pub domain: String,
    /// Optional: Let's Encrypt contact for certificate expiry notices.
    #[serde(default)]
    pub email: String,
    /// Held in memory for the duration of the task only, never persisted or logged.
    #[serde(default)]
    pub api_token: String,
    #[serde(default)]
    pub region: Option<String>,
    /// True when the user attaches a domain later; the server then uses `<ip>.sslip.io`.
    #[serde(default)]
    pub skip_domain: bool,
    /// Optional OpenSSH public key (`ssh-ed25519 AAAA... me@laptop`) for `root` on the new
    /// server. One-click hosts add it through their API, so the host sends no root password.
    #[serde(default)]
    pub ssh_key: String,
    /// Optional: keep everyone's files in an S3-compatible bucket instead of the server's disk.
    #[serde(default)]
    pub s3: Option<S3Settings>,
}

/// An S3-compatible bucket for the files folder (artcraftCloud's `docs/storage.md`). The two keys
/// go into the recipe's root-only `.env` on the new server; like the host API token they are never
/// stored (not in this browser, not on our server) or logged.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct S3Settings {
    /// `fsn1.your-objectstorage.com`, optionally with `https://` or `http://`, and a `:port`.
    #[serde(default)]
    pub endpoint: String,
    /// Optional for most providers (`fsn1`, `eu-central-1`).
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub access_key: String,
    #[serde(default)]
    pub secret_key: String,
}

// Hand-written so the secret can never end up in a log line.
impl std::fmt::Debug for S3Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Settings")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key", &"<redacted>")
            .field("secret_key", &"<redacted>")
            .finish()
    }
}

/// The access keys may only use characters that the recipe's `.env`, the shell and Docker Compose
/// all read literally. Real keys do.
pub fn valid_s3_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 256
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=_.@-".contains(c))
}

/// 3 to 63 characters: lowercase letters, digits, dots and dashes, starting and ending with a
/// letter or digit (what the recipe accepts).
pub fn valid_s3_bucket(b: &str) -> bool {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    (3..=63).contains(&b.len())
        && b.chars().all(|c| ok(c) || c == '.' || c == '-')
        && b.chars().next().is_some_and(ok)
        && b.chars().last().is_some_and(ok)
}

impl S3Settings {
    /// The endpoint without a trailing slash and without spaces around it.
    pub fn endpoint_clean(&self) -> String {
        self.endpoint.trim().trim_end_matches('/').to_string()
    }

    /// Checks every field; the error is user-facing and never contains a key.
    pub fn validate(&self) -> Result<(), String> {
        let endpoint = self.endpoint_clean();
        let (plain_http, rest) = match endpoint
            .strip_prefix("https://")
            .map(|r| (false, r))
            .or_else(|| endpoint.strip_prefix("http://").map(|r| (true, r)))
        {
            Some(v) => v,
            None => (false, endpoint.as_str()),
        };
        let (host, port) = match rest.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (rest, None),
        };
        // A provider has a real domain; a single-word host (a MinIO on a private network) only
        // makes sense over plain http.
        let host_ok = if plain_http {
            !host.is_empty()
                && host.len() <= 253
                && !host.starts_with(['-', '.'])
                && !host.ends_with(['-', '.'])
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        } else {
            valid_domain(host)
        };
        if !host_ok
            || port.is_some_and(|p| {
                !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().is_err()
            })
        {
            return Err("The endpoint should be a host name such as fsn1.your-objectstorage.com (https:// is added; use http://host:9000 only for a MinIO on a private network).".into());
        }
        let region = self.region.trim();
        if region.len() > 40
            || !region
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err("The region should be a short code such as fsn1 or eu-central-1.".into());
        }
        if !valid_s3_bucket(self.bucket.trim()) {
            return Err(
                "The bucket name should be 3 to 63 lowercase letters, digits, dots or dashes."
                    .into(),
            );
        }
        if !valid_s3_key(self.access_key.trim()) {
            return Err("The access key is missing or has a character other than letters, digits and + / = _ . @ - .".into());
        }
        if !valid_s3_key(self.secret_key.trim()) {
            return Err("The secret key is missing or has a character other than letters, digits and + / = _ . @ - .".into());
        }
        Ok(())
    }
}

// Hand-written so the API token can never end up in a log line.
impl std::fmt::Debug for DeployRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeployRequest")
            .field("provider", &self.provider)
            .field("mode", &self.mode)
            .field("domain", &self.domain)
            .field("email", &self.email)
            .field(
                "api_token",
                &if self.api_token.is_empty() {
                    "<none>"
                } else {
                    "<redacted>"
                },
            )
            .field("region", &self.region)
            .field("skip_domain", &self.skip_domain)
            .field("ssh_key", &(!self.ssh_key.trim().is_empty()))
            .field("s3", &self.s3)
            .finish()
    }
}

impl DeployRequest {
    /// The domain to configure, or `None` for the `<ip>.sslip.io` fallback.
    pub fn effective_domain(&self) -> Option<String> {
        let d = normalize_host(&self.domain);
        if self.skip_domain || d.is_empty() {
            None
        } else {
            Some(d)
        }
    }

    /// Checks the fields both the wizard and the server rely on. The error is user-facing.
    pub fn validate(&self) -> Result<(), String> {
        if host(&self.provider).is_none() {
            return Err("Pick a host from the list.".into());
        }
        if let Some(d) = self.effective_domain() {
            if !valid_domain(&d) {
                return Err(format!(
                    "“{d}” does not look like a domain name, e.g. cloud.example.eu."
                ));
            }
        } else if !self.skip_domain {
            return Err("Add your domain, or tick “set it up later”.".into());
        }
        let email = self.email.trim();
        if !email.is_empty() && !valid_email(email) {
            return Err("That email address does not look right.".into());
        }
        ssh_public_key(&self.ssh_key)?;
        if let Some(s3) = &self.s3 {
            s3.validate()?;
        }
        Ok(())
    }
}

/// Key types OpenSSH and Hetzner accept.
const SSH_KEY_TYPES: [&str; 8] = [
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
    "ssh-dss",
];

/// Checks an OpenSSH public key line and returns it tidied up (`type base64 [comment]`), or
/// `None` when the field is empty. Catches the usual mistakes: a private key, a fingerprint, or
/// a key broken over several lines.
pub fn ssh_public_key(input: &str) -> Result<Option<String>, String> {
    let k = input.trim();
    if k.is_empty() {
        return Ok(None);
    }
    if k.contains("PRIVATE KEY") {
        return Err("That is a private key; never paste it anywhere. Paste the public key instead: the contents of ~/.ssh/id_ed25519.pub (ends in .pub).".into());
    }
    let bad = || {
        Err("That does not look like an SSH public key. It is one line like “ssh-ed25519 AAAAC3… you@laptop”, the contents of ~/.ssh/id_ed25519.pub.".to_string())
    };
    if k.lines().count() != 1 || k.len() > 16_384 {
        return bad();
    }
    let mut parts = k.split_whitespace();
    let (Some(kind), Some(body)) = (parts.next(), parts.next()) else {
        return bad();
    };
    let comment = parts.collect::<Vec<_>>().join(" ");
    if kind == "ssh-dss" {
        return Err("DSA keys are no longer accepted by current OpenSSH. Use an ed25519 key: ssh-keygen -t ed25519".into());
    }
    if !SSH_KEY_TYPES.contains(&kind)
        || body.len() < 60
        || !body.starts_with("AAAA")
        || !body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
        || comment.chars().any(|c| c.is_control())
        || comment.len() > 200
    {
        return bad();
    }
    Ok(Some(if comment.is_empty() {
        format!("{kind} {body}")
    } else {
        format!("{kind} {body} {comment}")
    }))
}

/// A host name with at least two labels, letters, digits and inner hyphens only.
pub fn valid_domain(d: &str) -> bool {
    let labels: Vec<&str> = d.split('.').collect();
    d.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && !labels.last().unwrap().chars().all(|c| c.is_ascii_digit())
}

/// Deliberately simple: `local@domain`, no spaces or quotes, a valid domain.
pub fn valid_email(e: &str) -> bool {
    match e.rsplit_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && local.len() <= 64
                && local
                    .chars()
                    .all(|c| c.is_ascii_graphic() && !"\"'`<>()[],;:@\\".contains(c))
                && valid_domain(domain)
        }
        None => false,
    }
}

/// `203.0.113.10` -> `203-0-113-10.sslip.io`, the name the recipe uses when no domain is set.
pub fn sslip_domain(ipv4: &str) -> String {
    format!("{}.sslip.io", ipv4.replace('.', "-"))
}

/// Looks a host up by id.
pub fn host(id: &str) -> Option<&'static Host> {
    HOSTS.iter().find(|h| h.id == id)
}

/// Reply from `/api/deploy`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DeployAccepted {
    pub job_id: String,
    pub status: String,
}

/// Reply from `/api/cloud-init`: the recipe to paste into the host's panel.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CloudInitRecipe {
    pub yaml: String,
    /// `https://cloud.example.eu`, or `None` when it will be `https://<ip>.sslip.io`.
    pub url: Option<String>,
}

/// Reply from `/api/deploy/:id`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct JobStatus {
    pub job_id: String,
    /// queued, creating, booting, installing, done, failed, unknown
    pub status: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub ip: Option<String>,
    /// `https://...` once the server has an address.
    #[serde(default)]
    pub url: Option<String>,
    /// The generated admin login; only kept in the server's memory while the job lives.
    #[serde(default)]
    pub admin_user: Option<String>,
    #[serde(default)]
    pub admin_password: Option<String>,
}

/// `POST /api/verify`: what to check. The server only ever talks to `ipv4`/`ipv6` (never to
/// whatever the domain resolves to), and only when they are public addresses.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyRequest {
    /// `cloud.example.eu`; empty or `skip_domain` -> `<ip>.sslip.io`.
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub skip_domain: bool,
    /// The server's public IPv4 address, from the host's panel or the one-click job.
    pub ipv4: String,
    /// Optional: the server's IPv6 address, to check an AAAA record against.
    #[serde(default)]
    pub ipv6: String,
    /// Check MX, SPF, DMARC and DKIM too.
    #[serde(default)]
    pub mail: bool,
    /// The DKIM selector Stalwart shows (e.g. `202611e`); empty skips the DKIM check.
    #[serde(default)]
    pub dkim_selector: String,
}

/// How one check came out.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckState {
    /// Matches what we expect.
    Ok,
    /// Works, but worth a look.
    Warn,
    /// Wrong or missing; `fix` says what to change.
    Fail,
    /// Not there yet but expected to come (install running, certificate pending, DNS cache).
    Wait,
    /// Not checked (e.g. mail checks without a DKIM selector, or in sslip.io mode).
    Skip,
}

impl CheckState {
    pub fn label(self) -> &'static str {
        match self {
            CheckState::Ok => "OK",
            CheckState::Warn => "Check",
            CheckState::Fail => "Fix",
            CheckState::Wait => "Waiting",
            CheckState::Skip => "Skipped",
        }
    }
}

/// One line of the verify report.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Stable id: `a`, `aaaa`, `mail_a`, `mail_aaaa`, `mx`, `spf`, `dmarc`, `dkim`, `mail`, `https`.
    pub id: String,
    /// e.g. "A record for cloud.example.eu".
    pub label: String,
    pub state: CheckState,
    /// What we found, e.g. "203.0.113.10" or "no record".
    pub found: String,
    /// What we expect, when there is a single right answer.
    #[serde(default)]
    pub expected: Option<String>,
    /// What to do about it, for `warn`, `fail` and `wait`.
    #[serde(default)]
    pub fix: Option<String>,
}

/// Reply from `/api/verify`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    /// The name that was checked (the domain, or `<ip>.sslip.io`).
    pub host: String,
    /// The DNS zone it lives in (`example.com` for `cloud.example.com`).
    #[serde(default)]
    pub zone: String,
    /// `https://<host>`.
    pub url: String,
    pub checks: Vec<Check>,
    /// True when nothing is `fail` or `wait`: the cloud answers and DNS is right.
    pub ready: bool,
}

impl VerifyReport {
    pub fn count(&self, state: CheckState) -> usize {
        self.checks.iter().filter(|c| c.state == state).count()
    }

    pub fn https_ok(&self) -> bool {
        self.checks
            .iter()
            .any(|c| c.id == "https" && c.state == CheckState::Ok)
    }
}

/// The DNS zone (registrable domain) a host name lives in: `cloud.example.co.uk` ->
/// `example.co.uk`, using the Public Suffix List (feature `psl`, on in the server). Without it,
/// or for names the list doesn't know, the last two labels.
pub fn zone_of(host: &str) -> String {
    let host = normalize_host(host);
    #[cfg(feature = "psl")]
    if let Some(zone) = psl::domain_str(&host) {
        return zone.to_string();
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() <= 2 {
        host
    } else {
        labels[labels.len() - 2..].join(".")
    }
}

/// Lower-case, trimmed, without the trailing dot. Also accepts a typed URL
/// (`https://cloud.example.eu/path`, a port, or `//host`) and keeps only the host name.
pub fn normalize_host(host: &str) -> String {
    let mut s = host.trim();
    let lower = s.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .or_else(|| lower.strip_prefix("//"))
    {
        // The scheme prefix is ASCII, so the byte length matches the original.
        s = &s[s.len() - rest.len()..];
    }
    s = s.split(['/', '?', '#']).next().unwrap_or(s);
    if let Some((_, hostpart)) = s.rsplit_once('@') {
        s = hostpart;
    }
    if let Some((h, port)) = s.rsplit_once(':') {
        if !h.is_empty() && !h.contains(':') && port.chars().all(|c| c.is_ascii_digit()) {
            s = h;
        }
    }
    s.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// A record name as DNS panels want it: relative to the zone (`cloud`, `_dmarc.cloud`, `@`) or
/// fully qualified with the trailing dot (`cloud.example.com.`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsName {
    /// `cloud.example.com`, no trailing dot.
    pub fqdn: String,
    pub zone: String,
    /// `cloud`, or `@` for the zone apex.
    pub relative: String,
}

impl DnsName {
    pub fn new(fqdn: &str, zone: &str) -> DnsName {
        let fqdn = normalize_host(fqdn);
        let zone = normalize_host(zone);
        let relative = if fqdn == zone {
            "@".to_string()
        } else if let Some(r) = fqdn.strip_suffix(&format!(".{zone}")) {
            r.to_string()
        } else {
            // Not inside the zone (shouldn't happen): the full name is the only safe answer.
            format!("{fqdn}.")
        };
        DnsName {
            fqdn,
            zone,
            relative,
        }
    }

    /// `cloud.example.com.`
    pub fn full(&self) -> String {
        format!("{}.", self.fqdn)
    }

    pub fn is_apex(&self) -> bool {
        self.relative == "@"
    }

    /// "`cloud` (full name `cloud.example.com.`)" — for fix texts.
    pub fn describe(&self) -> String {
        format!("“{}” (full name “{}”)", self.relative, self.full())
    }

    /// What a panel that appends the zone creates when given the full name:
    /// `cloud.example.com.example.com`.
    pub fn doubled(&self) -> String {
        format!("{}.{}", self.fqdn, self.zone)
    }
}

/// Explains relative vs. full names, for the DNS table.
pub fn dns_name_note(host: &str) -> String {
    let host = normalize_host(host);
    let zone = zone_of(&host);
    let name = DnsName::new(&host, &zone);
    if name.is_apex() {
        format!(
            "Add these in the {zone} zone. “@” means {zone} itself; some panels want the full name instead (with the trailing dot: “{zone}.”) or leave the name empty."
        )
    } else {
        format!(
            "Add these in the {zone} zone. Most panels want the name relative to the zone (“{}”) and add “.{zone}” themselves; others want the full name with a trailing dot (“{}”). Typing the full name into a relative field creates {}, which won't work.",
            name.relative,
            name.full(),
            name.doubled()
        )
    }
}

/// The mail server's host name: `mail.<host>`, the name docs/mail.md in artcraft-cloud uses for
/// Stalwart's public host (MX target and the IMAP/SMTP name for mail apps).
pub fn mail_host(host: &str) -> String {
    format!("mail.{}", normalize_host(host))
}

/// DNS records the wizard hands the user.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DnsRecord {
    pub kind: String,
    /// Relative to the zone: `cloud`, `_dmarc.cloud`, `@`.
    pub name: String,
    /// Fully qualified with the trailing dot: `cloud.example.com.`.
    pub full_name: String,
    pub value: String,
    pub note: String,
}

/// Builds the copy-paste DNS table for `host` (the drive's address, apex or subdomain).
/// Mail records go on `host` itself, so addresses are `you@host`.
pub fn dns_records(host: &str, mail: bool, ip: &str) -> Vec<DnsRecord> {
    let host = normalize_host(host);
    let (zone, known) = if host.is_empty() {
        ("<domain>".to_string(), false)
    } else {
        (zone_of(&host), true)
    };
    let name = |fqdn: &str| {
        if known {
            let n = DnsName::new(fqdn, &zone);
            (n.relative.clone(), n.full())
        } else {
            (fqdn.to_string(), format!("{fqdn}."))
        }
    };
    let host_or = if known {
        host.clone()
    } else {
        "<domain>".to_string()
    };
    let ipv4 = if ip.is_empty() {
        "<server IPv4>".to_string()
    } else {
        ip.to_string()
    };
    let (n, f) = name(&host_or);
    let mut rows = vec![DnsRecord {
        kind: "A".into(),
        name: n,
        full_name: f,
        value: ipv4.clone(),
        note: "Points the drive at your server".into(),
    }];

    if mail {
        let mx_host = mail_host(&host_or);
        let (n, f) = name(&mx_host);
        rows.push(DnsRecord {
            kind: "A".into(),
            name: n,
            full_name: f,
            value: ipv4,
            note: "The mail server's name (MX target, IMAP/SMTP host for mail apps)".into(),
        });
        let (n, f) = name(&host_or);
        rows.push(DnsRecord {
            kind: "MX".into(),
            name: n.clone(),
            full_name: f.clone(),
            value: format!("10 {mx_host}."),
            note: "Incoming mail for addresses @ this name".into(),
        });
        rows.push(DnsRecord {
            kind: "TXT".into(),
            name: n,
            full_name: f,
            value: format!("v=spf1 mx a:{mx_host} ~all"),
            note: "SPF — authorises your server to send".into(),
        });
        let (n, f) = name(&format!("_dmarc.{host_or}"));
        rows.push(DnsRecord {
            kind: "TXT".into(),
            name: n,
            full_name: f,
            value: format!("v=DMARC1; p=quarantine; rua=mailto:postmaster@{host_or}"),
            note: if known && host != zone {
                "DMARC — without it, this subdomain inherits the policy of the parent domain's _dmarc record"
            } else {
                "DMARC — start at quarantine"
            }
            .into(),
        });
        let (n, f) = name(&format!("<selector>._domainkey.{host_or}"));
        rows.push(DnsRecord {
            kind: "TXT".into(),
            name: n,
            full_name: f,
            value: "v=DKIM1; k=rsa; p=<key from Stalwart>".to_string(),
            note: "DKIM — copy the selector and key from the domain's DNS records in Stalwart's admin after the first start".into(),
        });
    }

    rows
}

/// `POST /api/dns-records`: the records for a host, computed on the server (it has the Public
/// Suffix List, which would double the wizard's Wasm size).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct DnsPlanRequest {
    pub domain: String,
    #[serde(default)]
    pub mail: bool,
    #[serde(default)]
    pub ip: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DnsPlan {
    pub host: String,
    pub zone: String,
    /// Relative vs. full names, see [`dns_name_note`].
    pub note: String,
    pub records: Vec<DnsRecord>,
}

/// The whole table for `host`.
pub fn dns_plan(host: &str, mail: bool, ip: &str) -> DnsPlan {
    let host = normalize_host(host);
    DnsPlan {
        zone: zone_of(&host),
        note: dns_name_note(&host),
        records: dns_records(&host, mail, ip),
        host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_only_has_a_single_record() {
        let rows = dns_records("cloud.example.eu", false, "203.0.113.10");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, "A");
        assert_eq!(rows[0].name, "cloud");
        assert_eq!(rows[0].full_name, "cloud.example.eu.");
        assert_eq!(rows[0].value, "203.0.113.10");
    }

    #[test]
    fn apex_drive_only_with_unknown_ip_uses_a_placeholder() {
        let plan = dns_plan("artcraftcloud.com", false, "");
        assert_eq!(plan.host, "artcraftcloud.com");
        assert_eq!(plan.zone, "artcraftcloud.com");
        assert_eq!(plan.records.len(), 1);
        assert_eq!(
            (
                plan.records[0].kind.as_str(),
                plan.records[0].name.as_str(),
                plan.records[0].full_name.as_str(),
                plan.records[0].value.as_str()
            ),
            ("A", "@", "artcraftcloud.com.", "<server IPv4>")
        );
        assert!(plan.note.contains("“@”"));
    }

    fn names(rows: &[DnsRecord]) -> Vec<(&str, &str, &str)> {
        rows.iter()
            .map(|r| (r.kind.as_str(), r.name.as_str(), r.full_name.as_str()))
            .collect()
    }

    #[test]
    fn apex_records() {
        let rows = dns_records("Example.EU.", true, "203.0.113.10");
        assert_eq!(
            names(&rows),
            [
                ("A", "@", "example.eu."),
                ("A", "mail", "mail.example.eu."),
                ("MX", "@", "example.eu."),
                ("TXT", "@", "example.eu."),
                ("TXT", "_dmarc", "_dmarc.example.eu."),
                (
                    "TXT",
                    "<selector>._domainkey",
                    "<selector>._domainkey.example.eu."
                ),
            ]
        );
        assert_eq!(rows[2].value, "10 mail.example.eu.");
        assert_eq!(rows[3].value, "v=spf1 mx a:mail.example.eu ~all");
    }

    #[test]
    fn subdomain_records_are_relative_to_the_zone() {
        let rows = dns_records("cloud.example.com", true, "203.0.113.10");
        assert_eq!(
            names(&rows),
            [
                ("A", "cloud", "cloud.example.com."),
                ("A", "mail.cloud", "mail.cloud.example.com."),
                ("MX", "cloud", "cloud.example.com."),
                ("TXT", "cloud", "cloud.example.com."),
                ("TXT", "_dmarc.cloud", "_dmarc.cloud.example.com."),
                (
                    "TXT",
                    "<selector>._domainkey.cloud",
                    "<selector>._domainkey.cloud.example.com."
                ),
            ]
        );
        assert_eq!(rows[2].value, "10 mail.cloud.example.com.");
        assert!(rows[4].value.ends_with("postmaster@cloud.example.com"));
        assert!(rows[4].note.contains("inherits"));
    }

    #[test]
    #[cfg(feature = "psl")]
    fn nested_and_multi_part_suffixes() {
        assert_eq!(zone_of("a.b.example.com"), "example.com");
        assert_eq!(zone_of("cloud.example.co.uk"), "example.co.uk");
        assert_eq!(zone_of("example.co.uk"), "example.co.uk");
        assert_eq!(zone_of("x.y.example.com.au"), "example.com.au");
        // Unknown TLD: the list's default rule treats the last label as the suffix.
        assert_eq!(zone_of("cloud.example.notatld"), "example.notatld");
        let rows = dns_records("a.b.example.com", true, "");
        assert_eq!(rows[0].name, "a.b");
        assert_eq!(rows[1].name, "mail.a.b");
        assert_eq!(rows[4].name, "_dmarc.a.b");
        let rows = dns_records("cloud.example.co.uk", true, "");
        assert_eq!(rows[0].name, "cloud");
        assert_eq!(rows[0].full_name, "cloud.example.co.uk.");
        assert_eq!(rows[4].full_name, "_dmarc.cloud.example.co.uk.");
        let n = DnsName::new("cloud.example.co.uk", "example.co.uk");
        assert_eq!(n.doubled(), "cloud.example.co.uk.example.co.uk");
        assert!(dns_name_note("cloud.example.co.uk").contains("cloud.example.co.uk.example.co.uk"));
        assert!(dns_name_note("example.co.uk").contains("“@”"));
    }

    #[test]
    fn missing_ip_is_placeheld_not_invented() {
        let rows = dns_records("example.eu", true, "");
        assert_eq!(rows[0].value, "<server IPv4>");
        let rows = dns_records("", true, "");
        assert_eq!(rows[0].name, "<domain>");
    }

    #[test]
    fn registry_lists_ten_apps() {
        let reg = Registry::parse(include_str!("../../site/static/assets/apps.json")).unwrap();
        assert_eq!(reg.apps.len(), 10);
        assert!(reg.apps.iter().any(|a| a.id == "wordcraft"));
        assert!(reg
            .apps
            .iter()
            .all(|a| a.icon_path().starts_with("/assets/icons/")));
    }

    #[test]
    fn domains_and_emails() {
        assert!(valid_domain("cloud.example.eu"));
        assert!(valid_domain("xn--bcher-kva.example"));
        assert!(!valid_domain("example"));
        assert!(!valid_domain("-a.example.eu"));
        assert!(!valid_domain("a..eu"));
        assert!(!valid_domain("cloud.example.eu\nruncmd"));
        assert!(!valid_domain("1.2.3.4"));
        assert!(valid_email("me@example.eu"));
        assert!(!valid_email("me@example"));
        assert!(!valid_email("m e@example.eu"));
        assert!(!valid_email("me\"@example.eu"));
        assert_eq!(sslip_domain("203.0.113.10"), "203-0-113-10.sslip.io");
    }

    #[test]
    fn normalize_host_strips_a_typed_url() {
        assert_eq!(
            normalize_host("https://artcraftcloud.com"),
            "artcraftcloud.com"
        );
        assert_eq!(
            normalize_host("HTTPS://ArtcraftCloud.com./path?x=1#y"),
            "artcraftcloud.com"
        );
        assert_eq!(
            normalize_host("http://cloud.example.eu:443"),
            "cloud.example.eu"
        );
        assert_eq!(normalize_host("//cloud.example.eu/"), "cloud.example.eu");
        assert_eq!(normalize_host("  cloud.example.eu.  "), "cloud.example.eu");
        // IPv6-looking input is left alone (a numeric suffix is a port only when there is one colon).
        assert_eq!(normalize_host("2001:db8::1"), "2001:db8::1");
        let plan = dns_plan("https://artcraftcloud.com", false, "");
        assert_eq!(plan.host, "artcraftcloud.com");
        assert_eq!(plan.records[0].name, "@");
        assert_eq!(plan.records[0].value, "<server IPv4>");
    }

    #[test]
    fn request_validation_and_debug_hides_token() {
        let mut r = DeployRequest {
            provider: "hetzner".into(),
            mode: DeployMode::Drive,
            domain: "Cloud.Example.EU.".into(),
            email: String::new(),
            api_token: "super-secret".into(),
            region: None,
            skip_domain: false,
            ssh_key: String::new(),
            s3: None,
        };
        assert!(r.validate().is_ok());
        assert_eq!(r.effective_domain().as_deref(), Some("cloud.example.eu"));
        assert!(!format!("{r:?}").contains("super-secret"));
        r.domain = "https://artcraftcloud.com/".into();
        assert!(r.validate().is_ok());
        assert_eq!(r.effective_domain().as_deref(), Some("artcraftcloud.com"));
        r.domain.clear();
        assert!(r.validate().is_err());
        r.skip_domain = true;
        assert!(r.validate().is_ok());
        assert_eq!(r.effective_domain(), None);
        r.provider = "hostkey".into();
        assert!(r.validate().is_err());
    }

    #[test]
    fn ssh_public_keys() {
        let body = format!("AAAAC3NzaC1lZDI1NTE5AAAAI{}", "x".repeat(43));
        assert_eq!(ssh_public_key("  ").unwrap(), None);
        assert_eq!(
            ssh_public_key(&format!("  ssh-ed25519 {body}   gh@mac \n")).unwrap(),
            Some(format!("ssh-ed25519 {body} gh@mac"))
        );
        assert_eq!(
            ssh_public_key(&format!("ssh-ed25519 {body}")).unwrap(),
            Some(format!("ssh-ed25519 {body}"))
        );
        let private = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----";
        assert!(ssh_public_key(private).unwrap_err().contains("private key"));
        for bad in [
            "SHA256:abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG",
            "ssh-ed25519",
            "ssh-ed25519 AAAA",
            "ssh-foo AAAAC3NzaC1lZDI1NTE5AAAAIxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        ] {
            assert!(ssh_public_key(bad).is_err(), "{bad}");
        }
        assert!(ssh_public_key(&format!("ssh-ed25519 {body}\nssh-ed25519 {body}")).is_err());
        assert!(ssh_public_key(&format!("ssh-ed25519 {body}!")).is_err());
        assert!(ssh_public_key(&format!("ssh-dss {body}"))
            .unwrap_err()
            .contains("ed25519"));
        let mut r = DeployRequest {
            provider: "hetzner".into(),
            mode: DeployMode::Drive,
            domain: String::new(),
            email: String::new(),
            api_token: String::new(),
            region: None,
            skip_domain: true,
            ssh_key: "not a key".into(),
            s3: None,
        };
        assert!(r.validate().is_err());
        r.ssh_key = format!("ssh-ed25519 {body}");
        assert!(r.validate().is_ok());
        assert!(format!("{r:?}").contains("ssh_key: true"));
    }

    fn s3() -> S3Settings {
        S3Settings {
            endpoint: "fsn1.your-objectstorage.com".into(),
            region: "fsn1".into(),
            bucket: "my-files".into(),
            access_key: "AKIAEXAMPLE0123".into(),
            secret_key: "Zk3cret+/=_.@-Value9".into(),
        }
    }

    #[test]
    fn s3_settings_are_checked_and_never_printed() {
        assert!(s3().validate().is_ok());
        let mut r = DeployRequest {
            provider: "hetzner".into(),
            mode: DeployMode::Drive,
            domain: String::new(),
            email: String::new(),
            api_token: String::new(),
            region: None,
            skip_domain: true,
            ssh_key: String::new(),
            s3: Some(s3()),
        };
        assert!(r.validate().is_ok());
        let debug = format!("{r:?}");
        assert!(
            !debug.contains("Zk3cret") && !debug.contains("AKIAEXAMPLE"),
            "{debug}"
        );
        assert!(debug.contains("my-files"));
        // An old client that sends no s3 field still works.
        let old: DeployRequest =
            serde_json::from_str(r#"{"provider":"hetzner","mode":"drive","skip_domain":true}"#)
                .unwrap();
        assert!(old.s3.is_none());
        // Endpoints: with or without a scheme and a port; plain http for a private MinIO only.
        for good in [
            "s3.eu-central-003.backblazeb2.com",
            "https://s3.example.com/",
            "  s3.example.com:9000 ",
            "http://minio:9000",
            "http://10.0.0.5:9000",
        ] {
            let mut x = s3();
            x.endpoint = good.into();
            assert!(x.validate().is_ok(), "{good}");
        }
        for bad in [
            "",
            "minio",
            "https://minio",
            "ftp://s3.example.com",
            "s3.example.com/path",
            "s3.exa mple.com",
            "s3.example.com:",
            "s3.example.com:99999",
            "s3.example.com:80x",
            "-s3.example.com",
            "s3.example.com\n- x",
        ] {
            let mut x = s3();
            x.endpoint = bad.into();
            assert!(x.validate().is_err(), "{bad:?}");
        }
        for bad in [
            "",
            "ab",
            "My-Bucket",
            "-bucket",
            "bucket-",
            "my_bucket",
            "a b c",
        ] {
            let mut x = s3();
            x.bucket = bad.into();
            assert!(x.validate().is_err(), "{bad:?}");
        }
        for bad in [
            "",
            "has space",
            "quo\"te",
            "dollar$",
            "back`tick",
            "new\nline",
            "hash#",
            "semi;colon",
        ] {
            let mut x = s3();
            x.secret_key = bad.into();
            let err = x.validate().unwrap_err();
            assert!(!err.contains(bad.trim()) || bad.is_empty(), "{err}");
            let mut x = s3();
            x.access_key = bad.into();
            assert!(x.validate().is_err(), "{bad:?}");
        }
        let mut x = s3();
        x.region = String::new();
        assert!(x.validate().is_ok());
        x.region = "eu central".into();
        assert!(x.validate().is_err());
        r.s3.as_mut().unwrap().bucket = "X".into();
        assert!(r.validate().is_err());
    }

    #[test]
    fn catalog_covers_every_tier() {
        assert!(HOSTS.iter().any(|h| h.tier == Tier::Api));
        assert!(HOSTS.iter().any(|h| h.tier == Tier::Guided));
        assert!(!HOSTS.iter().any(|h| h.name.contains("Hostkey")));
    }
}
