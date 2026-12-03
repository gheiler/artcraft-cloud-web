//! The deploy wizard: what to run, which host, domain, then a one-click deploy (hosts with an
//! automated API client) or a filled-in cloud-init recipe to paste (every other host).

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use types::saved::{
    mask_recipe_secret, recipe_lacks_s3_keys, redact_recipe_keys, SavedPhase, SavedWizard, LAYOUT,
    SAVED_VERSION,
};
use types::{
    dns_plan, normalize_host, valid_domain, CloudInitRecipe, DeployAccepted, DeployMode,
    DeployRequest, DnsPlan, DnsPlanRequest, JobStatus, Port25, S3Settings, Tier, HOSTS,
};

use crate::help::Credentials;
use crate::saved;
use crate::verify::VerifyPanel;

#[derive(Clone, PartialEq)]
enum Status {
    Idle,
    Submitting,
    /// Job status from the server while the provider creates and boots the server.
    Running(JobStatus),
    /// The server is up (cloud-init is installing); the browser now waits for HTTPS.
    Up(JobStatus),
    /// A recipe to paste, for hosts we do not automate.
    Recipe(CloudInitRecipe),
    Failed(String),
}

fn tier_class(tier: Tier) -> &'static str {
    match tier {
        Tier::Api => "badge primary",
        Tier::Guided => "badge",
    }
}

fn step_class(current: u8, mine: u8) -> &'static str {
    if current == mine {
        "stepper-item on"
    } else if current > mine {
        "stepper-item done"
    } else {
        "stepper-item"
    }
}

fn port_class(p: Port25) -> &'static str {
    if p.bad() {
        "badge warning"
    } else {
        "badge success"
    }
}

/// Reads `{"error": "..."}` from a failed API reply.
async fn api_error(resp: gloo_net::http::Response) -> String {
    let status = resp.status();
    match resp.json::<serde_json::Value>().await {
        Ok(v) => v["error"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("Server returned {status}.")),
        Err(_) => format!("Server returned {status}, please try again."),
    }
}

fn copy_to_clipboard(text: String) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(&text);
    }
}

#[component]
pub fn DeployPage() -> impl IntoView {
    // Progress is kept in this browser's localStorage (never the API token), so a refresh
    // resumes: `/deploy` restores the draft, `/deploy?d=<id>` a run that was deployed.
    let boot = saved::boot();
    let init = boot.saved.clone();
    let run_id = StoredValue::new(init.id.clone());
    let (step, set_step) = signal(init.step);
    let (mode, set_mode) = signal(init.mode);
    let (provider_id, set_provider_id) = signal(
        HOSTS
            .iter()
            .find(|h| h.id == init.provider)
            .map(|h| h.id)
            .unwrap_or("hetzner"),
    );
    let (tier_filter, set_tier_filter) = signal(None::<Tier>);
    let (domain, set_domain) = signal(init.domain.clone());
    let (skip_domain, set_skip_domain) = signal(init.skip_domain);
    let (email, set_email) = signal(init.email.clone());
    // Memory only: never saved, and dropped as soon as the server exists.
    let (token, set_token) = signal(String::new());
    let (ssh_key, set_ssh_key) = signal(init.ssh_key.clone());
    // The optional S3 storage step. Where the bucket is is saved with the rest; the two keys are
    // memory only, like the token.
    let (s3_on, set_s3_on) = signal(init.s3_on);
    let (s3_endpoint, set_s3_endpoint) = signal(init.s3_endpoint.clone());
    let (s3_region, set_s3_region) = signal(init.s3_region.clone());
    let (s3_bucket, set_s3_bucket) = signal(init.s3_bucket.clone());
    let (s3_access, set_s3_access) = signal(String::new());
    let (s3_secret, set_s3_secret) = signal(String::new());
    let resume_job = match &init.phase {
        SavedPhase::Running { job_id } => Some(job_id.clone()),
        _ => None,
    };
    let (status, set_status) = signal(match init.phase.clone() {
        SavedPhase::Draft => Status::Idle,
        SavedPhase::Running { job_id } => Status::Running(JobStatus {
            job_id,
            status: "resuming".into(),
            detail: Some("Picking up where you left off".into()),
            ip: None,
            url: None,
            admin_user: None,
            admin_password: None,
        }),
        SavedPhase::Up { job } => Status::Up(job),
        SavedPhase::Recipe { recipe } => Status::Recipe(recipe),
    });
    let (error, set_error) = signal(None::<String>);
    let (login_saved, set_login_saved) = signal(init.login_saved);
    // "Clear saved data" was pressed: stop writing to storage for this page.
    let (cleared, set_cleared) = signal(false);
    let notice = boot.unknown.then_some(
        "That saved deploy is not in this browser (it was cleared, or the link is from another browser), so this is a fresh start.",
    );
    let restored = boot.restored && init.deployed();

    let selected = move || {
        HOSTS
            .iter()
            .find(|h| h.id == provider_id.get())
            .copied()
            .unwrap_or(HOSTS[0])
    };

    let (online, set_online) = signal(false);

    let request = move || DeployRequest {
        provider: selected().id.to_string(),
        mode: mode.get(),
        domain: normalize_host(&domain.get()),
        email: email.get(),
        api_token: token.get(),
        region: None,
        skip_domain: skip_domain.get(),
        ssh_key: ssh_key.get(),
        s3: s3_on.get().then(|| S3Settings {
            endpoint: s3_endpoint.get(),
            region: s3_region.get(),
            bucket: s3_bucket.get(),
            access_key: s3_access.get(),
            secret_key: s3_secret.get(),
        }),
    };

    Effect::new(move |_| {
        let phase = match status.get() {
            Status::Idle | Status::Submitting | Status::Failed(_) => SavedPhase::Draft,
            Status::Running(job) => SavedPhase::Running { job_id: job.job_id },
            Status::Up(job) => SavedPhase::Up { job },
            // The recipe carries the S3 keys; the copy kept in this browser has them emptied.
            Status::Recipe(recipe) => SavedPhase::Recipe {
                recipe: CloudInitRecipe {
                    yaml: redact_recipe_keys(&recipe.yaml),
                    url: recipe.url,
                },
            },
        };
        let state = SavedWizard {
            version: SAVED_VERSION,
            id: run_id.get_value(),
            step: step.get(),
            mode: mode.get(),
            provider: provider_id.get().to_string(),
            domain: domain.get(),
            skip_domain: skip_domain.get(),
            email: email.get(),
            ssh_key: ssh_key.get(),
            s3_on: s3_on.get(),
            s3_endpoint: s3_endpoint.get(),
            s3_region: s3_region.get(),
            s3_bucket: s3_bucket.get(),
            layout: LAYOUT,
            phase,
            login_saved: login_saved.get(),
        };
        if !cleared.get() {
            saved::save(&state);
        }
    });
    let clear_saved = move || {
        saved::remove(&run_id.get_value());
        saved::set_url(None);
        set_cleared.set(true);
    };

    // Polls the job until the server is up (status "installing") or the job failed. Also used
    // after a refresh, with the job id from storage.
    let poll = move |job_id: String| {
        spawn_local(async move {
            let url = format!("/api/deploy/{job_id}");
            let mut misses = 0;
            loop {
                TimeoutFuture::new(2000).await;
                let job = match Request::get(&url).send().await {
                    Ok(r) if r.status() == 404 => {
                        set_status.set(Status::Failed(
                            "artcraftcloud.com no longer knows this deploy (it keeps jobs in memory for an hour). If the server was created, it is in your host's console; its admin login is in /root/artcraft-admin-password.txt on the server.".into(),
                        ));
                        return;
                    }
                    Ok(r) if r.ok() => r.json::<JobStatus>().await.ok(),
                    _ => None,
                };
                let Some(job) = job else {
                    misses += 1;
                    if misses > 30 {
                        set_status.set(Status::Failed(
                            "Lost track of the deploy. Check your host's console.".into(),
                        ));
                        return;
                    }
                    continue;
                };
                match job.status.as_str() {
                    "installing" | "done" => {
                        // The verify panel in the "Up" view takes over from here.
                        set_status.set(Status::Up(job));
                        return;
                    }
                    "failed" => {
                        set_status.set(Status::Failed(
                            job.detail.unwrap_or_else(|| "Provisioning failed.".into()),
                        ));
                        return;
                    }
                    _ => set_status.set(Status::Running(job)),
                }
            }
        });
    };
    if let Some(job_id) = resume_job {
        poll(job_id);
    }

    let submit = move |_| {
        set_error.set(None);
        set_online.set(false);
        let host = selected();
        let req = request();
        if let Err(e) = req.validate() {
            set_error.set(Some(e));
            return;
        }
        if host.one_click() && req.api_token.trim().is_empty() {
            set_error.set(Some(format!(
                "{} needs an API token for one-click deploy.",
                host.name
            )));
            return;
        }
        set_status.set(Status::Submitting);

        if !host.one_click() {
            spawn_local(async move {
                let resp = match Request::post("/api/cloud-init").json(&req) {
                    Ok(r) => r.send().await,
                    Err(e) => {
                        set_status
                            .set(Status::Failed(format!("Could not encode the request: {e}")));
                        return;
                    }
                };
                match resp {
                    Ok(r) if r.ok() => match r.json::<CloudInitRecipe>().await {
                        Ok(recipe) => set_status.set(Status::Recipe(recipe)),
                        Err(e) => set_status.set(Status::Failed(format!("Bad response: {e}"))),
                    },
                    Ok(r) => set_status.set(Status::Failed(api_error(r).await)),
                    Err(e) => set_status.set(Status::Failed(format!("Request failed: {e}"))),
                }
            });
            return;
        }

        spawn_local(async move {
            let resp = match Request::post("/api/deploy").json(&req) {
                Ok(r) => r.send().await,
                Err(e) => {
                    set_status.set(Status::Failed(format!("Could not encode the request: {e}")));
                    return;
                }
            };
            let resp = match resp {
                Ok(r) if r.ok() => r,
                Ok(r) => {
                    set_status.set(Status::Failed(api_error(r).await));
                    return;
                }
                Err(e) => {
                    set_status.set(Status::Failed(format!("Request failed: {e}")));
                    return;
                }
            };
            let accepted: DeployAccepted = match resp.json().await {
                Ok(v) => v,
                Err(e) => {
                    set_status.set(Status::Failed(format!("Bad response: {e}")));
                    return;
                }
            };
            // The token and the bucket keys are not needed any more; drop them from the page too.
            set_token.set(String::new());
            set_s3_access.set(String::new());
            set_s3_secret.set(String::new());

            set_status.set(Status::Running(JobStatus {
                job_id: accepted.job_id.clone(),
                status: "queued".into(),
                detail: None,
                ip: None,
                url: None,
                admin_user: None,
                admin_password: None,
            }));
            poll(accepted.job_id);
        });
    };

    let mail = move || mode.get() == DeployMode::DriveMail;

    view! {
        <div class="container">
            <div class="wizard-head">
                <span class="kicker">"Deploy"</span>
                <h1>"Your own cloud in about ten minutes"</h1>
                <p>
                    "Pick what to run, choose an EU host, and we generate the exact cloud-init
                    recipe for it. No account, no fee — you pay the host directly."
                </p>
            </div>

            {notice.map(|n| view! {
                <div class="note-box info wizard-notice"><span class="ico">"ⓘ"</span><span class="small">{n}</span></div>
            })}
            {restored.then(|| view! {
                <div class="note-box info wizard-notice">
                    <span class="ico">"↻"</span>
                    <span class="small">"Restored from this browser: your deploy is below, and the checks picked up where they were."</span>
                </div>
            })}

            <div class="wizard">
                <aside class="stepper">
                    <button
                        class=move || step_class(step.get(), 1)
                        on:click=move |_| set_step.set(1)
                    >
                        <span class="n">{move || if step.get() > 1 { "✓" } else { "1" }}</span>
                        "What to run"
                    </button>
                    <button
                        class=move || step_class(step.get(), 2)
                        on:click=move |_| set_step.set(2)
                    >
                        <span class="n">{move || if step.get() > 2 { "✓" } else { "2" }}</span>
                        "Host & region"
                    </button>
                    <button
                        class=move || step_class(step.get(), 3)
                        on:click=move |_| set_step.set(3)
                    >
                        <span class="n">{move || if step.get() > 3 { "✓" } else { "3" }}</span>
                        "Domain"
                    </button>
                    <button
                        class=move || step_class(step.get(), 4)
                        on:click=move |_| set_step.set(4)
                    >
                        <span class="n">{move || if step.get() > 4 { "✓" } else { "4" }}</span>
                        "Storage"
                    </button>
                    <button
                        class=move || step_class(step.get(), 5)
                        on:click=move |_| set_step.set(5)
                    >
                        <span class="n">"5"</span>
                        "Deploy & verify"
                    </button>
                    <div class="stepper-foot tiny muted">
                        "API tokens and storage keys stay in memory for the few minutes the server takes to boot, then they are dropped. They are never stored, not on our server and not in this browser. (The server does keep them in its own root-only settings file.)"
                    </div>
                </aside>

                <div class="panel">
                    {move || match step.get() {
                        1 => view! {
                            <div class="panel-head">
                                <div>
                                    <h2>"What do you want to run?"</h2>
                                    <p>"Start with the drive, or add your own mail and calendar."</p>
                                </div>
                            </div>
                            <div class="choice-grid">
                                <button
                                    class=move || if mode.get() == DeployMode::Drive { "choice on" } else { "choice" }
                                    on:click=move |_| set_mode.set(DeployMode::Drive)
                                >
                                    <div class="choice-top">
                                        <h3>"Drive only"</h3>
                                        <span class="badge success">"Lightest"</span>
                                    </div>
                                    <div class="price">"€3–5" <small>"/ month"</small></div>
                                    <ul>
                                        <li>"Folder-backed drive + WebDAV"</li>
                                        <li>"All ten Craft apps"</li>
                                        <li>"Needs 1 GB RAM · 20 GB disk"</li>
                                    </ul>
                                </button>
                                <button
                                    class=move || if mode.get() == DeployMode::DriveMail { "choice on" } else { "choice" }
                                    on:click=move |_| set_mode.set(DeployMode::DriveMail)
                                >
                                    <div class="choice-top">
                                        <h3>"Drive + Mail"</h3>
                                        <span class="badge primary">"Most complete"</span>
                                    </div>
                                    <div class="price">"€5–7" <small>"/ month"</small></div>
                                    <ul>
                                        <li>"Everything in Drive"</li>
                                        <li>"Stalwart mail + calendar on your domain"</li>
                                        <li>"Needs 2 GB RAM · 40 GB disk"</li>
                                    </ul>
                                </button>
                            </div>
                            <div class="note-box info mt-20">
                                <span class="ico">"ⓘ"</span>
                                <span>
                                    "Both modes include automatic HTTPS. Mail needs outbound Port 25
                                    (or an EU relay) — we flag this per host."
                                </span>
                            </div>
                            <div class="panel-foot">
                                <span class="tiny muted">"Step 1 of 5"</span>
                                <button class="button primary" on:click=move |_| set_step.set(2)>
                                    "Choose a host →"
                                </button>
                            </div>
                        }.into_any(),

                        2 => view! {
                            <div class="panel-head">
                                <div>
                                    <h2>"Pick your European host"</h2>
                                    <p>
                                        {move || format!(
                                            "{} needs at least {} RAM and {} disk.",
                                            mode.get().label(),
                                            mode.get().ram(),
                                            mode.get().disk(),
                                        )}
                                    </p>
                                </div>
                            </div>
                            <div class="tier-tabs" role="tablist">
                                <button
                                    class=move || if tier_filter.get().is_none() { "tier-tab on" } else { "tier-tab" }
                                    on:click=move |_| set_tier_filter.set(None)
                                >
                                    "All"
                                </button>
                                <button
                                    class=move || if tier_filter.get() == Some(Tier::Api) { "tier-tab on" } else { "tier-tab" }
                                    on:click=move |_| set_tier_filter.set(Some(Tier::Api))
                                >
                                    "1-click API"
                                </button>
                                <button
                                    class=move || if tier_filter.get() == Some(Tier::Guided) { "tier-tab on" } else { "tier-tab" }
                                    on:click=move |_| set_tier_filter.set(Some(Tier::Guided))
                                >
                                    "Guided"
                                </button>
                            </div>
                            <div class="provider-grid">
                                {move || {
                                    let filter = tier_filter.get();
                                    HOSTS
                                        .iter()
                                        .filter(|h| filter.is_none_or(|t| t == h.tier))
                                        .map(|h| {
                                            let id = h.id;
                                            view! {
                                                <button
                                                    class=move || if provider_id.get() == id { "provider on" } else { "provider" }
                                                    on:click=move |_| set_provider_id.set(id)
                                                >
                                                    <div class="provider-top">
                                                        <h3>{h.name}</h3>
                                                        <span class=port_class(h.port25)>{h.port25.label()}</span>
                                                    </div>
                                                    <div class="meta">
                                                        {h.country} " · " {h.datacenters}
                                                    </div>
                                                    <div class="row">
                                                        <span class="badge">{h.price_from} " / mo"</span>
                                                        <span class=tier_class(h.tier)>{h.setup_label()}</span>
                                                    </div>
                                                    <div class="meta">{h.specs}</div>
                                                    <div class="tiny muted">{h.integration}</div>
                                                </button>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                            {move || {
                                let host = selected();
                                if host.port25.bad() && mail() {
                                    view! {
                                        <div class="note-box warn mt-20">
                                            <span class="ico">"⚠"</span>
                                            <span>
                                                <b>{host.name}</b> " — " {host.mail_note}
                                                " Plan on an EU outbound relay at first: "
                                                <a href="/guide#mail">"how"</a>"."
                                            </span>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! { <div></div> }.into_any()
                                }
                            }}
                            <div class="panel-foot">
                                <button class="button" on:click=move |_| set_step.set(1)>"← Back"</button>
                                <button class="button primary" on:click=move |_| set_step.set(3)>
                                    "Continue →"
                                </button>
                            </div>
                        }.into_any(),

                        3 => view! {
                            <div class="panel-head">
                                <div>
                                    <h2>"Domain and access"</h2>
                                    <p>"Where your cloud will live."</p>
                                </div>
                            </div>
                            <div class="form-grid">
                                <label class="field-label">
                                    "Domain"
                                    <span class="hint">"e.g. cloud.example.eu. You add one DNS record once the server has its IP."</span>
                                    <input
                                        class="field"
                                        type="text"
                                        placeholder="cloud.example.eu"
                                        autocomplete="off"
                                        spellcheck="false"
                                        prop:disabled=move || skip_domain.get()
                                        prop:value=move || domain.get()
                                        on:input=move |ev| set_domain.set(event_target_value(&ev))
                                        on:blur=move |ev| {
                                            let n = normalize_host(&event_target_value(&ev));
                                            if valid_domain(&n) {
                                                set_domain.set(n);
                                            }
                                        }
                                    />
                                </label>

                                <label class="check">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || skip_domain.get()
                                        on:change=move |ev| set_skip_domain.set(event_target_checked(&ev))
                                    />
                                    <span>
                                        "No domain yet, set it up later"
                                        <span class="tiny muted">
                                            " You get a free https://<server-ip>.sslip.io address with a real certificate; add your own domain whenever you like."
                                        </span>
                                    </span>
                                </label>

                                <label class="field-label">
                                    "Email for certificate notices (optional)"
                                    <span class="hint">"Given to Let's Encrypt only, so they can warn you if a certificate fails to renew."</span>
                                    <input
                                        class="field"
                                        type="email"
                                        placeholder="you@example.eu"
                                        prop:value=move || email.get()
                                        on:input=move |ev| set_email.set(event_target_value(&ev))
                                    />
                                </label>

                                {move || {
                                    let host = selected();
                                    if host.one_click() {
                                        view! {
                                            <label class="field-label">
                                                {format!("{} API token", host.name)}
                                                <span class="hint">
                                                    "Project › Security › API tokens › Generate, with Read & Write. Used once to create the server and never stored, not even in this browser: after a refresh, paste it again. Delete it afterwards if you like."
                                                </span>
                                                <input
                                                    class="field"
                                                    type="password"
                                                    autocomplete="off"
                                                    placeholder="paste your token"
                                                    prop:value=move || token.get()
                                                    on:input=move |ev| set_token.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label class="field-label">
                                                "SSH public key (optional)"
                                                <span class="hint">
                                                    {format!("For logging in to the server as root, e.g. the contents of ~/.ssh/id_ed25519.pub. We add it to your {0} project, so {0} sends no root password. Without one, {0} emails you a root password, and its web console always works.", host.name)}
                                                </span>
                                                <textarea
                                                    class="field mono ssh-key"
                                                    rows="2"
                                                    spellcheck="false"
                                                    autocomplete="off"
                                                    placeholder="ssh-ed25519 AAAAC3… you@laptop"
                                                    prop:value=move || ssh_key.get()
                                                    on:input=move |ev| set_ssh_key.set(event_target_value(&ev))
                                                ></textarea>
                                            </label>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="note-box">
                                                <span class="ico">"ⓘ"</span>
                                                <span>
                                                    {format!("{}: you order the server in their panel and paste the recipe we generate in the next step. No API token needed.", host.name)}
                                                </span>
                                            </div>
                                        }.into_any()
                                    }
                                }}

                                {move || {
                                    if skip_domain.get() || domain.get().trim().is_empty() {
                                        view! { <div></div> }.into_any()
                                    } else {
                                        view! {
                                            <div>
                                                <div class="spread mt-8">
                                                    <b class="small">"DNS records you will add"</b>
                                                    <span class="tiny muted">"At your registrar or DNS provider"</span>
                                                </div>
                                                <DnsTable domain=domain.get() mail=mail() ip=String::new() />
                                                <div class="tiny muted mt-8">
                                                    "The server IP is filled in once the server exists; DKIM appears after Stalwart's first start."
                                                </div>
                                            </div>
                                        }.into_any()
                                    }
                                }}
                            </div>
                            <div class="panel-foot">
                                <button class="button" on:click=move |_| set_step.set(2)>"← Back"</button>
                                <button class="button primary" on:click=move |_| set_step.set(4)>
                                    "Continue →"
                                </button>
                            </div>
                        }.into_any(),

                        4 => view! {
                            <div class="panel-head">
                                <div>
                                    <h2>"Where should the files live?"</h2>
                                    <p>"Optional. By default files are kept on the server's own disk."</p>
                                </div>
                            </div>
                            <div class="form-grid">
                                <label class="check">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || s3_on.get()
                                        on:change=move |ev| set_s3_on.set(event_target_checked(&ev))
                                    />
                                    <span>
                                        "Store files in an S3 bucket"
                                        <span class="tiny muted">
                                            " Any S3-compatible storage: Hetzner Object Storage, Backblaze B2, Wasabi, MinIO, Amazon S3. The server mounts it as the files folder; sharing, trash and WebDAV work as usual."
                                        </span>
                                    </span>
                                </label>
                                {move || if s3_on.get() {
                                    view! {
                                        <label class="field-label">
                                            "Endpoint"
                                            <span class="hint">"Your provider's S3 address, e.g. fsn1.your-objectstorage.com or s3.us-west-004.backblazeb2.com (https:// is added)."</span>
                                            <input
                                                class="field"
                                                type="text"
                                                placeholder="fsn1.your-objectstorage.com"
                                                autocomplete="off"
                                                spellcheck="false"
                                                prop:value=move || s3_endpoint.get()
                                                on:input=move |ev| set_s3_endpoint.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <label class="field-label">
                                            "Region (optional)"
                                            <span class="hint">"A short code such as fsn1 or eu-central-1. Some providers need it, many ignore it."</span>
                                            <input
                                                class="field"
                                                type="text"
                                                placeholder="fsn1"
                                                autocomplete="off"
                                                spellcheck="false"
                                                prop:value=move || s3_region.get()
                                                on:input=move |ev| set_s3_region.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <label class="field-label">
                                            "Bucket"
                                            <span class="hint">"Create it first at your provider. A bucket of its own is best."</span>
                                            <input
                                                class="field"
                                                type="text"
                                                placeholder="my-artcraft-files"
                                                autocomplete="off"
                                                spellcheck="false"
                                                prop:value=move || s3_bucket.get()
                                                on:input=move |ev| set_s3_bucket.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <label class="field-label">
                                            "Access key"
                                            <span class="hint">"Make a key that can read, write and delete in this bucket only."</span>
                                            <input
                                                class="field"
                                                type="text"
                                                autocomplete="off"
                                                spellcheck="false"
                                                placeholder="access key ID"
                                                prop:value=move || s3_access.get()
                                                on:input=move |ev| set_s3_access.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <label class="field-label">
                                            "Secret key"
                                            <span class="hint">"Never stored, not even in this browser: after a refresh, paste the access key and secret again. It goes into the server's root-only settings file and is never shown in logs."</span>
                                            <input
                                                class="field"
                                                type="password"
                                                autocomplete="off"
                                                placeholder="secret access key"
                                                prop:value=move || s3_secret.get()
                                                on:input=move |ev| set_s3_secret.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <div class="note-box warn">
                                            <span class="ico">"⚠"</span>
                                            <span class="small">
                                                "Needs a Linux server with FUSE (every host here has it). Folder renames copy each file inside, and the first open of a file downloads it, so a bucket is slower than the disk. The accounts and settings stay on the server, so back it up as usual. "
                                                <a href="https://github.com/gheiler/artcraft-cloud/blob/main/docs/storage.md" target="_blank" rel="noopener">"Read the details"</a>"."
                                            </span>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! { <div></div> }.into_any()
                                }}
                            </div>
                            <div class="panel-foot">
                                <button class="button" on:click=move |_| set_step.set(3)>"← Back"</button>
                                <button class="button primary" on:click=move |_| {
                                    // Say what is wrong here rather than on the last step.
                                    if s3_on.get_untracked() {
                                        if let Some(s3) = request().s3 {
                                            if let Err(e) = s3.validate() {
                                                set_error.set(Some(e));
                                                return;
                                            }
                                        }
                                    }
                                    set_error.set(None);
                                    set_step.set(5)
                                }>
                                    "Review →"
                                </button>
                            </div>
                            {move || error.get().map(|e| view! { <div class="error-text mt-16">{e}</div> })}
                        }.into_any(),

                        _ => view! {
                            <div class="panel-head">
                                <div>
                                    <h2>{move || if selected().one_click() { "Review and deploy" } else { "Review and get your recipe" }}</h2>
                                    <p>{move || if selected().one_click() {
                                        "One last look before we create your server."
                                    } else {
                                        "We fill in the cloud-init recipe; you paste it when you order the server."
                                    }}</p>
                                </div>
                            </div>
                            <div class="review">
                                <div class="review-row">
                                    <span class="k">"Mode"</span>
                                    <span class="v">{move || mode.get().label()}</span>
                                </div>
                                <div class="review-row">
                                    <span class="k">"Host"</span>
                                    <span class="v">
                                        {move || format!("{} · {}", selected().name, selected().country)}
                                    </span>
                                </div>
                                <div class="review-row">
                                    <span class="k">"Address"</span>
                                    <span class="v">
                                        {move || if skip_domain.get() || normalize_host(&domain.get()).is_empty() {
                                            "https://<server-ip>.sslip.io".to_string()
                                        } else {
                                            format!("https://{}", normalize_host(&domain.get()))
                                        }}
                                    </span>
                                </div>
                                <div class="review-row">
                                    <span class="k">"Server size"</span>
                                    <span class="v">
                                        {move || format!("{} RAM · {} disk or more", mode.get().ram(), mode.get().disk())}
                                    </span>
                                </div>
                                <div class="review-row">
                                    <span class="k">"Files"</span>
                                    <span class="v">{move || if s3_on.get() {
                                        format!("S3 bucket {}/{}", s3_endpoint.get().trim().trim_start_matches("https://").trim_end_matches('/'), s3_bucket.get().trim())
                                    } else {
                                        "on the server's disk".to_string()
                                    }}</span>
                                </div>
                                {move || (mail() && (skip_domain.get() || domain.get().trim().is_empty())).then(|| view! {
                                    <div class="review-row">
                                        <span class="k">"Mail"</span>
                                        <span class="v">"off until you add your own domain"</span>
                                    </div>
                                })}
                                <div class="review-row">
                                    <span class="k">"Setup"</span>
                                    <span class="v">{move || selected().setup_label()}</span>
                                </div>
                                {move || selected().one_click().then(|| view! {
                                    <div class="review-row">
                                        <span class="k">"Root login"</span>
                                        <span class="v">{move || if ssh_key.get().trim().is_empty() {
                                            format!("{} emails you a root password", selected().name)
                                        } else {
                                            "your SSH key".to_string()
                                        }}</span>
                                    </div>
                                })}
                            </div>

                            {move || match status.get() {
                                Status::Idle | Status::Submitting => view! { <div></div> }.into_any(),
                                Status::Running(job) => view! {
                                    <div class="status-box mt-20">
                                        <div class="status-line">
                                            <span class="spinner"></span>
                                            <b>"Creating your server…"</b>
                                            <span class="muted tiny">{job.detail.unwrap_or(job.status)}</span>
                                        </div>
                                        <div class="progress indeterminate"><div class="progress-bar"></div></div>
                                        <div class="tiny muted">"This takes about a minute. Keep this page open."</div>
                                    </div>
                                }.into_any(),
                                Status::Up(job) => {
                                    let url = job.url.clone().unwrap_or_default();
                                    let ip = job.ip.clone().unwrap_or_default();
                                    let user = job.admin_user.clone().unwrap_or_else(|| "admin".into());
                                    let password = job.admin_password.clone().unwrap_or_default();
                                    let custom = !skip_domain.get() && !domain.get().trim().is_empty();
                                    let link = url.clone();
                                    view! {
                                        <div class="status-box mt-20">
                                            <div class="status-line">
                                                {move || if online.get() {
                                                    view! { <span class="badge success"><span class="dot"></span>"Online"</span> }.into_any()
                                                } else {
                                                    view! { <span class="spinner"></span> }.into_any()
                                                }}
                                                <b>{move || if online.get() { "Your cloud is ready" } else { "Server created, installing artcraftCloud…" }}</b>
                                                <span class="tiny muted">{ip.clone()}</span>
                                            </div>
                                            {move || (!online.get()).then(|| view! {
                                                <div class="progress indeterminate"><div class="progress-bar"></div></div>
                                            })}
                                            <div class="small">
                                                {move || if online.get() { "Open " } else { "In 5–10 minutes (the first start downloads the apps) it answers at " }}
                                                <a href=link.clone() target="_blank" rel="noopener"><b>{link.clone()}</b></a>
                                            </div>
                                            <Credentials
                                                url=url.clone()
                                                ip=ip.clone()
                                                user=user
                                                password=password
                                                ssh_key=!ssh_key.get_untracked().trim().is_empty()
                                                provider=selected().name.to_string()
                                                mail=mail()
                                                domain=custom.then(|| normalize_host(&domain.get_untracked()))
                                                on_saved=Callback::new(move |_| set_login_saved.set(true))
                                            />
                                            {custom.then(|| view! {
                                                <div>
                                                    <b class="small">"Add these DNS records now"</b>
                                                    <DnsTable domain=domain.get_untracked() mail=mail() ip=ip.clone() />
                                                    <div class="tiny muted mt-8">"HTTPS starts working a few minutes after the A record is live."</div>
                                                </div>
                                            })}
                                            <VerifyPanel
                                                domain=domain.get_untracked()
                                                skip_domain=skip_domain.get_untracked()
                                                mail=mail()
                                                ip=ip.clone()
                                                on_online=Callback::new(move |_| set_online.set(true))
                                            />
                                            {move || (online.get() && login_saved.get() && !cleared.get()).then(|| view! {
                                                <div class="note-box info">
                                                    <span class="ico">"✓"</span>
                                                    <div class="spread small">
                                                        <span>"Your cloud is up and you saved the login. Remove the copy this browser keeps?"</span>
                                                        <button class="button small primary" on:click=move |_| clear_saved()>"Clear saved data"</button>
                                                    </div>
                                                </div>
                                            })}
                                            <SavedNote cleared=cleared on_clear=Callback::new(move |_| clear_saved()) login=true />
                                            <TipCard />
                                        </div>
                                    }.into_any()
                                }
                                Status::Recipe(recipe) => {
                                    let host = selected();
                                    let yaml = recipe.yaml.clone();
                                    let address = recipe.url.clone().unwrap_or_else(|| "https://<server-ip>.sslip.io".into());
                                    view! {
                                        <div class="status-box mt-20">
                                            <ol class="recipe-steps small">
                                                <li>
                                                    "Order an Ubuntu 24.04 (or Debian 12) x86 server at "
                                                    <a href=host.url target="_blank" rel="noopener"><b>{host.name}</b></a>
                                                    {format!(" with at least {} RAM.", mode.get_untracked().ram())}
                                                </li>
                                                <li>"Paste the recipe below into the “cloud-init”, “user data” or “recipe” box while ordering."</li>
                                                <li>{format!("The first start takes 5–10 minutes. Enter the server's IP below to watch DNS and HTTPS; then open {address}. The admin login is in /root/artcraft-admin-password.txt (log in with SSH: cat /root/artcraft-admin-password.txt).")}</li>
                                            </ol>
                                            <div class="spread">
                                                <b class="small">"artcraft-cloud.yaml"</b>
                                                <button class="button small primary" on:click={
                                                    let yaml = yaml.clone();
                                                    move |_| copy_to_clipboard(yaml.clone())
                                                }>"Copy recipe"</button>
                                            </div>
                                            {recipe_lacks_s3_keys(&yaml).then(|| view! {
                                                <div class="note-box warn">
                                                    <span class="ico">"⚠"</span>
                                                    <span class="small">"This recipe came back from this browser, which never keeps the storage keys. Fill in ARTCRAFT_S3_ACCESS_KEY_ID and ARTCRAFT_S3_SECRET_ACCESS_KEY below, or go back and generate it again."</span>
                                                </div>
                                            })}
                                            {s3_on.get_untracked().then(|| view! {
                                                <div class="tiny muted">"The secret key is hidden on screen. “Copy recipe” copies the real one, and the recipe is not saved with it anywhere."</div>
                                            })}
                                            <pre class="recipe">{mask_recipe_secret(&yaml)}</pre>
                                            <div class="tiny muted">
                                                "No cloud-init box at your host? On the fresh server, save this as artcraft-cloud.yaml and run: sudo cloud-init single --name write_files --file artcraft-cloud.yaml && sudo bash /opt/artcraft/install.sh"
                                            </div>
                                            {(!skip_domain.get_untracked() && !domain.get_untracked().trim().is_empty()).then(|| view! {
                                                <div>
                                                    <b class="small">"DNS records to add"</b>
                                                    <DnsTable domain=domain.get_untracked() mail=mail() ip=String::new() />
                                                </div>
                                            })}
                                            <VerifyPanel
                                                domain=domain.get_untracked()
                                                skip_domain=skip_domain.get_untracked()
                                                mail=mail()
                                            />
                                            <SavedNote cleared=cleared on_clear=Callback::new(move |_| clear_saved()) login=false />
                                            <TipCard />
                                        </div>
                                    }.into_any()
                                }
                                Status::Failed(msg) => view! {
                                    <div class="status-box mt-20">
                                        <div class="status-line">
                                            <span class="badge danger">"Failed"</span>
                                        </div>
                                        <div class="error-text">{msg}</div>
                                    </div>
                                }.into_any(),
                            }}

                            {move || error.get().map(|e| view! { <div class="error-text mt-16">{e}</div> })}
                            {move || matches!(status.get(), Status::Idle | Status::Submitting | Status::Failed(_)).then(|| view! {
                                <div class="tiny muted mt-16">"Your choices are kept in this browser while you work, so a refresh loses nothing. The API token and the storage keys never are."</div>
                            })}

                            <div class="panel-foot">
                                <button class="button" on:click=move |_| {
                                    // A created server stays put; only a draft or failure resets.
                                    if !matches!(status.get_untracked(), Status::Running(_) | Status::Up(_)) {
                                        set_status.set(Status::Idle);
                                    }
                                    set_step.set(4)
                                }>"← Back"</button>
                                <button
                                    class="button primary"
                                    disabled=move || matches!(status.get(), Status::Submitting | Status::Running(_) | Status::Up(_))
                                    on:click=submit
                                >
                                    {move || match (status.get(), selected().one_click()) {
                                        (Status::Up(_), _) => "Deployed ✓",
                                        (Status::Recipe(_), _) => "Regenerate recipe",
                                        (_, true) => "Deploy my cloud",
                                        (_, false) => "Get my recipe",
                                    }}
                                </button>
                            </div>
                        }.into_any(),
                    }}
                </div>
            </div>
        </div>
    }
}

/// What this browser keeps, and the button that forgets it.
#[component]
fn SavedNote(cleared: ReadSignal<bool>, on_clear: Callback<()>, login: bool) -> impl IntoView {
    view! {
        <div class="saved-note tiny muted">
            {move || if cleared.get() {
                view! { <span>"Removed from this browser. A refresh now starts a new deploy. " <a href="/deploy">"Start a new deploy"</a></span> }.into_any()
            } else {
                let what = if login {
                    "your choices, the server's IP and the admin login"
                } else {
                    "your choices and this recipe"
                };
                view! {
                    <span>
                        {format!("Saved only in this browser, so a refresh or the link in the address bar brings you back here: {what}. Never the API token or the storage keys, and nothing on our server. ")}
                        <a href="/deploy">"Start a new deploy"</a>
                    </span>
                    <button class="button small" on:click=move |_| on_clear.run(())>"Clear saved data"</button>
                }.into_any()
            }}
        </div>
    }
}

/// The records come from `/api/dns-records`: the server knows the Public Suffix List, so
/// `cloud.example.co.uk` gets names relative to `example.co.uk`. A client-side plan is shown
/// immediately (and kept if the request fails), so the table is never left blank.
#[component]
fn DnsTable(domain: String, mail: bool, ip: String) -> impl IntoView {
    let host = normalize_host(&domain);
    let fallback = if valid_domain(&host) {
        Some(dns_plan(&host, mail, &ip))
    } else {
        None
    };
    let invalid = !host.is_empty() && fallback.is_none();
    let host_for_req = host.clone();
    let ip_for_req = ip.clone();
    let plan = LocalResource::new(move || {
        let req = DnsPlanRequest {
            domain: host_for_req.clone(),
            mail,
            ip: ip_for_req.clone(),
        };
        async move {
            if !valid_domain(&req.domain) {
                return Err(String::new());
            }
            let builder = Request::post("/api/dns-records")
                .json(&req)
                .map_err(|_| "Couldn't build the request for DNS records.".to_string())?;
            let resp = builder
                .send()
                .await
                .map_err(|_| {
                    "Couldn't reach the server for DNS record names. The table below uses a simple guess; check the names if your domain uses a multi-part suffix such as .co.uk."
                        .to_string()
                })?;
            if !resp.ok() {
                return Err(api_error(resp).await);
            }
            resp.json::<DnsPlan>()
                .await
                .map_err(|_| "The server's DNS record reply couldn't be read.".to_string())
        }
    });
    view! {
        {invalid.then(|| {
            let shown = if host.is_empty() { domain.clone() } else { host.clone() };
            view! {
                <div class="error-text mt-8">
                    {format!("“{shown}” does not look like a domain name, e.g. cloud.example.eu.")}
                </div>
            }
        })}
        {move || {
            let remote = plan.get().map(|p| p.take());
            let (rows, err) = match remote {
                Some(Ok(remote_plan)) => (Some(remote_plan), None),
                Some(Err(e)) => {
                    let msg = if e.is_empty() {
                        None
                    } else {
                        Some(e)
                    };
                    (fallback.clone(), msg)
                }
                None => (fallback.clone(), None),
            };
            match rows {
                None => {
                    if invalid {
                        view! { <div></div> }.into_any()
                    } else if host.is_empty() {
                        view! { <div class="tiny muted mt-8">"Enter a valid domain to see the DNS records."</div> }.into_any()
                    } else {
                        view! { <div class="tiny muted mt-8">"Working out the record names…"</div> }.into_any()
                    }
                }
                Some(plan) => view! {
                    {err.map(|e| view! { <div class="error-text mt-8">{e}</div> })}
                    <div class="note-box info mt-8 tiny"><span class="ico">"ⓘ"</span><span>{plan.note}</span></div>
                    <div class="table-wrap mt-8">
                        <table class="dns-table">
                            <thead>
                                <tr><th>"Type"</th><th>"Name"</th><th>"Value"</th></tr>
                            </thead>
                            <tbody>
                                {plan.records
                                    .into_iter()
                                    .map(|r| view! {
                                        <tr>
                                            <td><b>{r.kind}</b></td>
                                            <td>
                                                <code>{r.name}</code>
                                                <div class="dns-full"><span class="muted">"full: "</span><code>{r.full_name}</code></div>
                                            </td>
                                            <td><code>{r.value}</code></td>
                                        </tr>
                                    })
                                    .collect_view()}
                            </tbody>
                        </table>
                    </div>
                }.into_any(),
            }
        }}
    }
}

#[component]
fn TipCard() -> impl IntoView {
    view! {
        <div class="tip-card">
            <span>"No fees, ever. If this saved you a weekend, a coffee or a beer keeps it going."</span>
            <a class="button small" href=site::TIP_URL target="_blank" rel="noopener">"☕ Buy me a coffee"</a>
        </div>
    }
}
