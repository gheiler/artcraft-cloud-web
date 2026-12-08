use leptos::prelude::*;

#[component]
pub fn GuidePage() -> impl IntoView {
    view! {
        <section class="section">
            <div class="container">
                <div class="section-head">
                    <span class="kicker">"Guide"</span>
                    <h2>"The savvy quick reference"</h2>
                    <p>
                        "Everything the wizard does, written out. Use this if you prefer a terminal,
                        or want to understand the recipe before running it."
                    </p>
                </div>

                <div class="doc">
                    <nav class="doc-nav">
                        <a href="#prereqs">"1. What you need"</a>
                        <a href="#recipe">"2. The cloud-init recipe"</a>
                        <a href="#compose">"3. By hand: Compose + Caddy"</a>
                        <a href="#dns">"4. DNS records"</a>
                        <a href="#mail">"5. Mail & Port 25"</a>
                        <a href="#storages">"6. Storages: files in an S3 bucket"</a>
                        <a href="#backups">"7. Backups"</a>
                    </nav>

                    <div class="prose">
                        <h2 id="prereqs">"1. What you need"</h2>
                        <ul>
                            <li>"A fresh Ubuntu 24.04 or Debian 12 x86_64 VPS with at least 1 GB RAM (2 GB for mail)."</li>
                            <li>"A domain, with access to its DNS records."</li>
                            <li>"Ports 22, 80 and 443 open. Add 25, 465 and 993 for mail (the stack does not expose 587)."</li>
                            <li>"About 20 GB of disk for Drive-only, 40 GB with mail — less if the files live in an S3 bucket instead (see 6)."</li>
                        </ul>

                        <h2 id="recipe">"2. The cloud-init recipe"</h2>
                        <p>
                            "The wizard fills in "
                            <a href="https://github.com/gheiler/artcraft-cloud/blob/main/deploy/cloud-init/artcraft-cloud.yaml" target="_blank" rel="noopener">
                                <code>"deploy/cloud-init/artcraft-cloud.yaml"</code>
                            </a>
                            " and nothing else. Edit the four values at the top yourself and paste it into your host's
                            “user data” box when you create the server:"
                        </p>
                        <pre><code>{r#"ARTCRAFT_DOMAIN=cloud.example.eu   # empty: https://<ip>.sslip.io
ARTCRAFT_ACME_EMAIL=you@example.eu  # optional
ARTCRAFT_ADMIN_PASSWORD=            # empty: generated
ARTCRAFT_MAIL=0                     # 1 also starts Stalwart
"#}</code></pre>
                        <p>
                            "It installs Docker, opens 22/80/443 in ufw, runs artcraftCloud behind Caddy with
                            automatic HTTPS, and writes the admin login to "
                            <code>"/root/artcraft-admin-password.txt"</code>
                            ". Watch it with " <code>"tail -f /var/log/artcraft-install.log"</code>
                            ". Change a value later in " <code>"/opt/artcraft/.env"</code> " and run "
                            <code>"bash /opt/artcraft/install.sh"</code> " again."
                        </p>
                        <p>
                            "That admin login is for the artcraftCloud website, not for SSH. You log in to the
                            server itself as root with the SSH key or root password your host set up when you
                            ordered it; if you have neither, use your host's web console."
                        </p>

                        <h2 id="compose">"3. By hand: Docker Compose + Caddy"</h2>
                        <p>
                            "Prefer to do it yourself? Use artcraftCloud's "
                            <a href="https://github.com/gheiler/artcraft-cloud/blob/main/compose.yaml" target="_blank" rel="noopener"><code>"compose.yaml"</code></a>
                            " and put Caddy in front:"
                        </p>
                        <pre><code>{r#"git clone https://github.com/gheiler/artcraft-cloud && cd artcraft-cloud
    ARTCRAFT_PUBLIC_URL=https://cloud.example.eu \
ARTCRAFT_ADMIN_PASSWORD='choose-a-long-one' docker compose up -d

# /etc/caddy/Caddyfile
cloud.example.eu {
    reverse_proxy localhost:8080
}
"#}</code></pre>
                        <p>
                            "HTTPS matters beyond looks: WebGPU and clipboard access in the Craft apps
                            require a secure context."
                        </p>

                        <h2 id="dns">"4. DNS records"</h2>
                        <p>"Point the drive and, if you use mail, the mail host at your server:"</p>
                        <div class="table-wrap">
                            <table class="dns-table">
                                <thead>
                                    <tr><th>"Type"</th><th>"Name"</th><th>"Value"</th></tr>
                                </thead>
                                <tbody>
                                    <tr><td><b>"A"</b></td><td><code>"@"</code></td><td><code>"203.0.113.10"</code></td></tr>
                                    <tr><td><b>"A"</b></td><td><code>"mail"</code></td><td><code>"203.0.113.10"</code></td></tr>
                                    <tr><td><b>"MX"</b></td><td><code>"@"</code></td><td><code>"10 mail.example.eu."</code></td></tr>
                                    <tr><td><b>"TXT"</b></td><td><code>"@"</code></td><td><code>"v=spf1 mx a:mail.example.eu ~all"</code></td></tr>
                                    <tr><td><b>"TXT"</b></td><td><code>"_dmarc"</code></td><td><code>"v=DMARC1; p=quarantine; rua=mailto:postmaster@example.eu"</code></td></tr>
                                    <tr><td><b>"TXT"</b></td><td><code>"<selector>._domainkey"</code></td><td><code>"v=DKIM1; ... (from Stalwart's admin after the first start)"</code></td></tr>
                                </tbody>
                            </table>
                        </div>
                        <p class="small muted">
                            "Names are relative to your zone (example.eu); “@” is the zone itself. On a
                            subdomain such as cloud.example.eu every name gets the subdomain: “cloud”,
                            “mail.cloud”, MX and SPF on “cloud”, “_dmarc.cloud” and
                            “<selector>._domainkey.cloud”. Some DNS panels want the full name with a
                            trailing dot instead (“cloud.example.eu.”); typing the full name into a
                            relative field creates cloud.example.eu.example.eu. Without its own
                            “_dmarc.cloud” record, a subdomain inherits the parent domain's DMARC policy.
                            The wizard shows both forms and checks them for you."
                        </p>

                        <h2 id="mail">"5. Mail and Port 25"</h2>
                        <p>
                            "Incoming mail works as soon as MX and the firewall are right. Outbound is
                            the hard part: many providers block Port 25 for new accounts, and shared
                            IPs are often flagged."
                        </p>
                        <ul>
                            <li>"Hetzner: opens after 30 days and one paid invoice."</li>
                            <li>"AlphaVPS, EuroNodes: open a ticket after the domain resolves."</li>
                            <li>"Netcup: flip the mail toggle in the SCP panel."</li>
                            <li>"Contabo: expect shared-IP reputation work; a relay is safer."</li>
                        </ul>
                        <p>
                            "If you want mail today, keep Stalwart for inbound and send outbound
                            through an EU relay:"
                        </p>
                        <pre><code>{r#"# Stalwart outbound relay (example)
[queue.outbound]
hostname = "smtp.scaleway.example"
port = 587
tls = "starttls"
"#}</code></pre>

                        <h2 id="storages">"6. Storages: files in an S3 bucket"</h2>
                        <p>
                            "By default every file is a plain folder under "
                            <code>"/opt/artcraft/data"</code>
                            " on the server's disk, and nothing needs setting up. When the disk gets
                            tight, or you want the files off the box entirely, artcraftCloud can keep
                            them in an "
                            <b>"S3-compatible bucket"</b>
                            " instead: Hetzner Object Storage, Backblaze B2, Wasabi, MinIO or Amazon S3.
                            The app talks to the bucket itself over HTTPS with signed requests — no
                            FUSE, no rclone container, no mount."
                        </p>
                        <ul>
                            <li>"Buckets are added " <b>"live, from the app"</b> ": sign in as an admin and open "
                                <b>"Storages"</b> " in the admin menu. No SSH, no .env, no restart."</li>
                            <li>"Fill in endpoint, bucket, optional region and prefix, and the two keys, then press "
                                <b>"Test connection"</b> " — it does one read and one write against the
                                bucket before anything is saved."</li>
                            <li>"The keys are " <b>"sealed in the database"</b> " with the server's secret key:
                                never sent to the browser, never logged, never in .env or a Compose file."</li>
                            <li>"Each person's files live under their own prefix in the bucket, folders are
                                zero-byte markers, so the bucket stays a plain, portable copy that any S3
                                tool can read."</li>
                            <li>"You choose who may use a bucket (everyone, or picked people under People),
                                and which storage " <b>"new people start in"</b> ". People see a storage
                                picker in the Drive and can switch between the ones they are allowed to use;
                                the choice survives reloads and shared links."</li>
                        </ul>
                        <p>
                            "The server's disk stays available as a storage of its own: it can be renamed,
                            granted per person and set as the home storage, but not removed — the database
                            and apps live beside it. Removing a bucket storage removes its files for good,
                            and its people fall back to the server's disk."
                        </p>
                        <p>
                            "Two limits to know: renaming or moving a " <i>"folder"</i> " in a bucket costs
                            one server-side copy per file inside (fast for hundreds, minutes for hundreds
                            of thousands), and buckets report no free space, so quotas live at the
                            provider. Full details, providers and limits: "
                            <a href="https://github.com/gheiler/artcraft-cloud/blob/main/docs/storage.md" target="_blank" rel="noopener">
                                <code>"docs/storage.md"</code>
                            </a> "."
                        </p>

                        <h2 id="backups">"7. Backups"</h2>
                        <p>
                            "The app keeps everything under " <code>"/opt/artcraft/data"</code> " — the SQLite
                            database, the secret key and the files (as long as they are on the server's disk
                            rather than in a bucket). Back it up like any directory:"
                        </p>
                        <pre><code>{r#"rsync -a --delete /opt/artcraft/data/ backup-host:/srv/artcraft/
# or, on the same box:
tar czf /var/backups/artcraft-$(date +%F).tgz -C /opt/artcraft data
"#}</code></pre>
                        <p>
                            "Mail is not in there: Stalwart keeps its mailboxes in the Docker volume "
                            <code>"stalwart-data"</code> " and its settings in " <code>"stalwart-config"</code>
                            " (on disk as " <code>"artcraft_stalwart-data"</code> " and "
                            <code>"artcraft_stalwart-config"</code> " when the stack runs from "
                            <code>"/opt/artcraft"</code> "). Stop Stalwart for a moment so its database is
                            consistent, archive both volumes through its container, and start it again:"
                        </p>
                        <pre><code>{r#"cd /opt/artcraft
docker compose --profile mail stop stalwart
docker run --rm --volumes-from artcraft-mail -v /var/backups:/backup alpine \
  tar czf /backup/artcraft-mail-$(date +%F).tgz -C / var/lib/stalwart etc/stalwart
docker compose --profile mail start stalwart
"#}</code></pre>
                        <p>
                            "To restore, stop Stalwart, run the same container with "
                            <code>"tar xzf /backup/artcraft-mail-<date>.tgz -C /"</code>
                            " instead (the container exists once install.sh has run with mail on), and start it again."
                        </p>
                        <p>
                            "With an S3 storage, the bucket holds the files but not the accounts: keep the
                            " <code>"/opt/artcraft/data"</code> " backup for the database and secret key, and
                            back the files up at the provider (replication, or "
                            <code>"rclone sync"</code> " to a second bucket)."
                        </p>
                        <p>
                            "Because the drive stores plain folders, you can also pull individual files
                            over WebDAV or SFTP without a special tool."
                        </p>

                        <div class="cta-band mt-40">
                            <div>
                                <h2>"Prefer the wizard?"</h2>
                                <p>"It generates this exact stack, with your domain and mode, and runs the checks for you."</p>
                            </div>
                            <div class="cta-actions">
                                <a class="button primary large" href="/deploy">"Open the wizard"</a>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    }
}
