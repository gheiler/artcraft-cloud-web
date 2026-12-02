# Hosting artcraftcloud.com on a netcup VPS

One VPS, two containers: the app (one binary, serves the pages, the `/deploy`
wizard and the API) and Caddy (TLS, ports 80/443). Nothing is stored, so there
are no backups to worry about: rebuilding or restarting loses nothing.

## 1. Order the VPS

In the netcup SCP (Server Control Panel), install a **Debian 12 (bookworm)**
image, x86_64. The image build (Rust + the Wasm toolchain) is the only heavy
part: a plan with **4 GB RAM or more** builds comfortably. On a 2 GB plan add
swap first (see Troubleshooting).

While you are in the SCP: under *Network → Firewall*, netcup ships no external
firewall by default; we open 22/80/443 with ufw below. Set your SSH public key
or root password when ordering.

## 2. DNS

Point the domain's `A` (and `AAAA` if you use IPv6) record at the server's IP,
at your DNS provider. Caddy cannot get a certificate until this resolves, so do
it before the first start. No domain yet: set `DOMAIN=<ip>.sslip.io` instead.

## 3. Server setup

SSH in as root and run:

```sh
# Docker Engine + Compose plugin
curl -fsSL https://get.docker.com | sh

# firewall: ssh, http, https only
apt-get update && apt-get install -y ufw
ufw allow 22/tcp && ufw allow 80/tcp && ufw allow 443/tcp
ufw --force enable
```

## 4. Deploy the app

### Automatic (recommended): merge to main

GitHub Actions does the deploying (`.github/workflows/cd.yml`): after CI is
green on main it builds the image, pushes it to `ghcr.io`, then SSHes into the
server, pulls and restarts the stack, and checks `/healthz`.

1. On the server, once:
   ```sh
   apt-get install -y git
   git clone https://github.com/gheiler/artcraft-cloud-web /opt/artcraft-cloud-web
   cd /opt/artcraft-cloud-web/deploy
   cp .env.example .env
   nano .env            # set DOMAIN
   ```
2. On GitHub, add three repository secrets (*Settings → Secrets and variables →
   Actions*): `SSH_HOST` (the VPS IP), `SSH_USER` (`root`, or any user in the
   `docker` group) and `SSH_KEY` (a private key whose public half is in that
   user's `authorized_keys`).
3. Merge to main. On the first run, GitHub creates the `ghcr.io` package
   **private** — flip it to public once (*your profile → Packages →
   artcraft-cloud-web → Package settings → Change visibility*), or the server's
   `docker compose pull` is denied. The image is stateless distroless with no
   secrets baked in, so publishing it is safe.

If the SSH deploy step fails before the stack exists (e.g. you add the secrets
before cloning on the server), the workflow clones `/opt/artcraft-cloud-web`
itself and copies `.env.example` — edit `DOMAIN` in it on the server, then
re-run the failed job.

### Manual fallback: build on the VPS

```sh
apt-get install -y git
git clone https://github.com/gheiler/artcraft-cloud-web /opt/artcraft-cloud-web
cd /opt/artcraft-cloud-web/deploy
cp .env.example .env
nano .env            # set DOMAIN
docker compose up -d --build
```

Without CD this is the only way; it compiles the workspace and the Wasm wizard
on the VPS (roughly 10-20 minutes on a 4 GB VPS).

Either way, then check:

```sh
docker compose ps                 # web and caddy Up
curl -fsS https://<your-domain>/healthz   # ok
curl -fsS https://<your-domain>/ | grep -q "Your European server" && echo site-ok
```

## 5. Updating

With CD, updates happen on every merge to main — nothing to do on the server.
The 2 GB-plan swap advice only matters for manual builds.

Without CD:

```sh
cd /opt/artcraft-cloud-web && git pull && cd deploy
docker compose up -d --build     # rebuilds only what changed (layer + cargo cache)
docker image prune -f
```

There is no downtime to worry about beyond the seconds `docker compose` takes
to swap containers; the app holds no state between requests.

## Day-2 commands

```sh
docker compose logs -f web        # app logs (tracing)
docker compose logs -f caddy      # TLS / proxy logs
docker compose restart web
docker compose down               # stops both; certificates survive in a volume
```

## Troubleshooting

- **`/deploy` answers 503** — the wizard bundle is missing from the image; the
  Dockerfile builds it with trunk, so this means a failed build step. Check
  `docker compose build web` output.
- **Build killed / OOM on a 2 GB plan** — add swap and rebuild:
  ```sh
  fallocate -l 4G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
  echo '/swapfile none swap sw 0 0' >> /etc/fstab
  ```
- **Caddy gets no certificate** — the domain's A record must point at this
  server and ports 80/443 must be reachable. Check with
  `dig +short <domain>` and `ufw status`.
- **Rate limits look wrong behind Caddy** — `ACW_TRUST_PROXY=1` is already set
  in compose.yaml; it makes the app rate-limit by the last `X-Forwarded-For`
  entry, which Caddy sets.
