//! Pieces shown once a server exists: which login is which, and what to check when HTTPS takes
//! longer than it should.

use leptos::prelude::*;
use types::saved::login_file;

fn copy_to_clipboard(text: String) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(&text);
    }
}

/// The two logins a new server has, kept apart on purpose: people try the app password for SSH.
#[component]
pub fn Credentials(
    /// `https://cloud.example.eu`
    url: String,
    ip: String,
    user: String,
    password: String,
    /// True when the user gave us an SSH public key for root.
    ssh_key: bool,
    /// "Hetzner"
    provider: String,
    /// Drive + Mail: explain the mail logins too.
    #[prop(optional)]
    mail: bool,
    /// The user's own domain (mail needs one); `None` in sslip.io mode.
    #[prop(optional_no_strip)]
    domain: Option<String>,
    /// Called when the password was copied or the login downloaded.
    #[prop(optional, into)]
    on_saved: Option<Callback<()>>,
) -> impl IntoView {
    let pw_copy = password.clone();
    let ssh = format!("ssh root@{ip}");
    let file = format!(
        "data:text/plain;charset=utf-8,{}",
        String::from(js_sys::encode_uri_component(&login_file(
            &url, &user, &password
        )))
    );
    let saved = move || {
        if let Some(cb) = on_saved {
            cb.run(())
        }
    };
    view! {
        <div class="secret-box">
            <div class="spread">
                <b class="small">"artcraftCloud admin login (the website)"</b>
                <span class="row-gap">
                    <button class="button small" on:click=move |_| { copy_to_clipboard(pw_copy.clone()); saved() }>"Copy password"</button>
                    <a class="button small" href=file download="artcraft-cloud-login.txt" on:click=move |_| saved()>"Download login"</a>
                </span>
            </div>
            <div class="mono">"user: " {user} <br /> "password: " {password}</div>
            <div class="tiny muted">
                {format!("Sign in with this at {url}. It is not the server's SSH or root password. Save it in your password manager now; it is also on the server in /root/artcraft-admin-password.txt. Our server keeps nothing.")}
            </div>
        </div>
        {match (mail, domain) {
            (false, _) => None,
            (true, Some(domain)) => Some(view! {
                <div class="note-box info">
                    <span class="ico">"✉"</span>
                    <div class="login-help">
                        <b>"Mail: nothing to set up"</b>
                        <span>{format!("The recipe starts Stalwart (the mail server), connects artcraftCloud to it and gives everyone a mailbox: yours is admin@{domain}, with the password above, and MailCraft opens it without asking. Each person's mailbox password is their artcraftCloud password. Publish the DNS records below so mail from outside arrives.")}</span>
                        <span class="tiny muted">{format!("Stalwart has its own administrator, mailadmin@{domain}, separate from the login above; you rarely need it. It is saved on the server in /root/artcraft-mail-admin.txt.")}</span>
                    </div>
                </div>
            }.into_any()),
            (true, None) => Some(view! {
                <div class="note-box warn">
                    <span class="ico">"!"</span>
                    <div class="login-help">
                        <b>"Mail waits for your own domain"</b>
                        <span>{format!("Mail needs a domain of your own, so the recipe left it off for now. Once you have one, point it at {ip}, set ARTCRAFT_DOMAIN in /opt/artcraft/.env and run bash /opt/artcraft/install.sh: mail is then set up and connected by itself.")}</span>
                    </div>
                </div>
            }.into_any()),
        }}
        <div class="note-box info">
            <span class="ico">"ⓘ"</span>
            <div class="login-help">
                <b>"Server login (SSH as root): only for maintenance"</b>
                {if ssh_key {
                    view! {
                        <span>"Use the SSH key you added: " <code>{ssh.clone()}</code>
                        ". Password login for root is off."</span>
                    }.into_any()
                } else {
                    view! {
                        <span>{format!("You added no SSH key, so {provider} emailed a root password to the main address of your {provider} account. Log in with ")}
                        <code>{ssh.clone()}</code>
                        " and that password; you must choose a new one at first login."</span>
                    }.into_any()
                }}
                <span class="tiny muted">
                    {format!("Locked out? {provider}'s web console needs no SSH: Cloud Console › your server › Console (the >_ button). Rescue › Reset root password gives you a new root password.")}
                </span>
            </div>
        </div>
    }
}

/// What to check when `https://<host>/healthz` does not answer after a few minutes.
#[component]
pub fn WaitHints(
    /// `cloud.example.eu` or `<ip>.sslip.io`
    host: String,
    ip: String,
    /// True for the user's own domain (DNS is then theirs to set).
    custom: bool,
) -> impl IntoView {
    let url = format!("https://{host}");
    view! {
        <div class="note-box warn wait-hints">
            <span class="ico">"!"</span>
            <div>
                <b class="small">"Taking longer than usual? Check these, in this order:"</b>
                <ol class="small">
                    {custom.then(|| view! {
                        <li>
                            {format!("DNS: an A record for {host} must point to {ip}. Check with ")}
                            <code>{format!("dig +short {host}")}</code>
                            ". If you added it only just now, your computer or router may remember the earlier “not found” for up to 30 minutes; try the link on your phone over mobile data."
                        </li>
                    })}
                    <li>
                        "Certificate: Caddy asks Let's Encrypt for one as soon as the name points at the server; it retries on its own. A certificate from your registrar is not used and does not get in the way. On the server: "
                        <code>"docker logs artcraft-caddy 2>&1 | grep -iE 'certificate|error'"</code>
                    </li>
                    <li>"Firewall: ports 80 and 443 must be open. With a Hetzner Cloud Firewall, allow inbound TCP 80 and 443."</li>
                    <li>
                        "Install: the first start downloads about 550 MB. On the server: "
                        <code>"tail -n 30 /var/log/artcraft-install.log"</code>
                        " and "
                        <code>"docker ps"</code>
                    </li>
                </ol>
                <a href=url.clone() target="_blank" rel="noopener"><b>{format!("Open {url} anyway")}</b></a>
            </div>
        </div>
    }
}
