# artcraftCloud Web

The website for [artcraftCloud](https://github.com/gheiler/artcraft-cloud) at
[artcraftcloud.com](https://artcraftcloud.com): what it is, the apps, a comparison of European VPS
hosts, a self-hosting guide, and a deploy wizard that boots your own artcraftCloud.

Rust everywhere, one binary: **Axum** serves server-rendered pages and the deploy API, and a small
**Leptos (Wasm)** app runs only on `/deploy`. Nothing is stored: no database, no accounts, no
cookies, no analytics. See [plan.md](plan.md) for the product plan.

## Layout

```
crates/
├── types/    # shared structs: hosts, DeployRequest, validation, DNS records
├── site/     # the public pages (/, /apps, /hosts, /guide) as Leptos markup, rendered to HTML
│   └── static/assets/   # site.css, fonts, app icons, screenshots, apps.json
├── server/   # Axum: pages, /assets, /deploy, the API, Hetzner client, cloud-init filler
│   └── templates/artcraft-cloud.yaml   # copy of artcraft-cloud's deploy/cloud-init recipe
└── wizard/   # Leptos CSR app for /deploy only (built with trunk)
```

## How deploying works

1. The visitor picks Drive or Drive + Mail, a host, and a domain (or none: the server then
   answers at `https://<ip>.sslip.io` with a real certificate).
2. **One-click (Hetzner today):** they paste a Read & Write API token. The server creates the VM
   with the filled-in cloud-init recipe, trying cheaper types and other EU locations when Hetzner
   has no capacity, waits until it runs, and shows the address, DNS records and a generated admin
   login once. The Verify panel then re-checks DNS and `https://<host>/healthz` until it answers.
3. **Every other host:** `/api/cloud-init` returns the same recipe filled in, to paste into the
   host's "user data" / "cloud-init" box when ordering. The visitor then enters the server's IP
   in the Verify panel.
4. **Verify (`/api/verify`):** checks the A record (and AAAA if any) against the server's IP,
   with mail also `mail.<host>`, MX, SPF, DMARC (`_dmarc.<host>`) and (given Stalwart's selector)
   DKIM (`<selector>._domainkey.<host>`), then
   `GET https://<host>/healthz`. Each check says what was found, what was expected and how to fix
   it; the wizard re-checks every 15 s until everything passes. In sslip.io mode the mail checks
   are skipped (mail needs a domain).

**Subdomains:** every record lives at the host's own name, so `cloud.example.co.uk` gets
`cloud`, `mail.cloud`, MX/SPF on `cloud`, `_dmarc.cloud` and `<selector>._domainkey.cloud` in the
`example.co.uk` zone. The zone comes from the Public Suffix List (`psl`, server-side only, via the
`types` crate's `psl` feature; `POST /api/dns-records` hands the wizard the table), with both the
relative and the full name (`cloud.example.co.uk.`). Verify fixes name both, spot a doubled name
(`cloud.example.co.uk.example.co.uk`) and MX/SPF put on the parent domain by mistake, and report
a missing `_dmarc.<sub>` as a warning when the parent's DMARC policy applies.

**Verify safety:** HTTP goes only to the IP the visitor entered, pinned for the TLS name, so a
domain pointing at internal addresses can't be used to reach them; that IP must be public
unicast (no private, loopback, link-local, CGNAT, benchmarking, multicast or documentation
ranges), port 443 only, no redirects or proxies, 6 s timeout, 4 KB read. DNS goes to Cloudflare's
public resolvers, uncached. Limits: 12 checks a minute per client, 20 a minute per checked
server, 16 at once. Nothing is stored.

The recipe is the one in artcraft-cloud (`deploy/cloud-init/artcraft-cloud.yaml`), so people who
install by hand run the same thing. After it changes there, run `scripts/sync-cloud-init.sh`
(`--check` only compares; `--ref <branch>` or a local checkout path picks the source). CI runs the
check against the ref in `scripts/cloud-init.ref` (`main`; a branch while a recipe change waits in
an artcraft-cloud PR, or a release tag such as `v0.2.0` so the wizard hands out exactly that
release, whose recipe pins the matching image; see artcraft-cloud `docs/releasing.md`): drift
fails the build, and a ref without the recipe only warns.

**Tokens:** the API token lives only inside the task that creates the server and is dropped when
it ends; it is never written to disk or logged (`DeployRequest`'s `Debug` redacts it). Jobs, and
the generated admin password, stay in memory for an hour and are gone on restart.

**Storage keys:** the optional "Store files in an S3 bucket" step (step 4) sends an endpoint, region,
bucket, access key and secret with the request. The two keys are handled like the token: memory
only in the page, dropped after a one-click deploy, never saved or logged (`S3Settings`' `Debug`
redacts them), and written only into the recipe's `.env` lines (every value is validated first, so
nothing but plain values reaches the YAML). The page shows the secret masked; "Copy recipe" copies the
real one; the recipe kept in localStorage has both key lines emptied (`types::saved`). The step needs
a recipe that has the `ARTCRAFT_S3_*` lines and an image that supports them: until the recipe at
`scripts/cloud-init.ref` has them, the server answers "not in this recipe version yet" rather than
hand out a recipe that would keep files on the disk. Note that for one-click Hetzner the recipe, keys
included, becomes the server's cloud-init user data, which stays in the project and on the server.

**In the browser:** the wizard keeps its progress in localStorage (`types::saved`), keyed by a
random id, so a refresh loses nothing; after "Deploy my cloud" the address becomes
`/deploy?d=<id>` and reloading it resumes the job polling and the checks. Saved: the choices (and where the S3 bucket is), the
SSH public key and, once deployed, the server's IP and admin login. Never the API token or the S3 keys. The page
says so and has "Clear saved data" (offered again once the cloud is online and the login was
copied or downloaded). An unknown id starts fresh.

**Logins:** the wizard's password is for the artcraftCloud web admin (`admin`), not for SSH. For
root, the one-click form takes an optional SSH public key (`ssh_key`). It is added to the Hetzner
project through `/ssh_keys` (an existing copy is reused) and passed as the server's `ssh_keys`, so
Hetzner sends no root password and leaves root password login off. Without a key, Hetzner emails a
root password to the account's main address. Hetzner's web console works either way.

## API

| Route | |
| --- | --- |
| `POST /api/cloud-init` | `DeployRequest` JSON -> `{ yaml, url }` |
| `POST /api/deploy` | `DeployRequest` JSON with `api_token` and an optional `ssh_key` -> `{ job_id }` (one-click hosts only) |
| `GET /api/deploy/{job_id}` | status: `creating`, `booting`, `installing` (server up), `failed` |
| `POST /api/dns-records` | `{ domain, mail, ip }` -> `DnsPlan` (`zone`, `note`, `records[]` with relative `name` and `full_name`) |
| `POST /api/verify` | `VerifyRequest` JSON (`domain`, `skip_domain`, `ipv4`, `ipv6`, `mail`, `dkim_selector`) -> `VerifyReport` (`checks[]` with `state` ok/warn/fail/wait/skip, `found`, `expected`, `fix`; `ready`) |
| `GET /healthz` | `ok` |

## Prerequisites

```sh
# one-time (rust-toolchain.toml installs the wasm target and components on first use)
cargo install trunk --locked
```

## Run it (development)

```sh
# terminal 1: the wizard, rebuilt on every change
cd crates/wizard && trunk watch

# terminal 2: the site on http://127.0.0.1:3000
ACW_ALLOW_DEMO=1 cargo run -p server
```

Pages and CSS are read on each request (CSS from `crates/site/static`), the wizard from
`crates/wizard/dist`. With `ACW_ALLOW_DEMO=1`, the API token `demo` runs a pretend Hetzner deploy,
handy for trying the wizard without creating a server.

| Variable | Default | |
| --- | --- | --- |
| `ACW_LISTEN` | `127.0.0.1:3000` | address to listen on (`0.0.0.0:8080` in the image) |
| `ACW_STATIC_DIR` | `crates/site/static` | CSS, fonts and images, served at `/assets` |
| `ACW_WIZARD_DIR` | `crates/wizard/dist` | the trunk build, served at `/deploy` |
| `ACW_ALLOW_DEMO` | `0` | `1` enables the `demo` token, and canned `/api/verify` answers for documentation IPs (203.0.113.x; a domain containing `ready` passes everything) |
| `ACW_TRUST_PROXY` | `0` | `1` behind Caddy: rate-limit by the last `X-Forwarded-For` entry |
| `ACW_HETZNER_API` | `https://api.hetzner.cloud/v1` | for tests against a mock |
| `RUST_LOG` | `info` | log filter |

## Docker

```sh
docker build -t artcraft-cloud-web .
docker run -d -p 8080:8080 artcraft-cloud-web
```

Put it behind any TLS reverse proxy (Caddy, Traefik). The image runs as non-root on distroless.

## Debugging for Rust newcomers

### 1. Read the compiler — it is your best friend

`cargo build` / `cargo check` print the file, line, and often the exact fix.
`cargo check` is faster than `cargo build` because it skips code generation:

```sh
cargo check          # fast type-check of the whole workspace
cargo build          # full build
cargo clippy         # extra lints / suggestions
cargo fmt            # auto-format
```

Warnings are not errors. Each one points at code that is unused or suspicious.
Fix them before they pile up (this repo currently builds with **zero warnings**).

### 2. Backend logs

The server uses `tracing`. Control verbosity with `RUST_LOG`:

```sh
RUST_LOG=info  cargo run -p server   # default
RUST_LOG=debug cargo run -p server   # verbose
RUST_LOG=tower_http=debug,info cargo run -p server
```

Logs look like:

```
INFO artcraft_cloud_web: listening on http://127.0.0.1:3000
INFO server: deploy started job=3f9c… provider=hetzner mode=Drive demo=true
```

### 3. Panics and backtraces

When Rust panics you get a message + line. For a full stack trace:

```sh
RUST_BACKTRACE=1 cargo run -p server
```

In the browser, the wizard calls `console_error_panic_hook::set_once()` in
`crates/wizard/src/main.rs`, so panics appear as readable errors in the
browser devtools console instead of `unreachable executed`.

### 4. Step-through debugging (breakpoints)

Use **VS Code** with these extensions:

- `rust-analyzer` — autocomplete, inline errors, go-to-definition
- `CodeLLDB` — native debugger

Then add a `.vscode/launch.json`:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "lldb",
      "request": "launch",
      "name": "Debug server",
      "cargo": { "args": ["build", "-p", "server"] },
      "cwd": "${workspaceFolder}",
      "env": { "RUST_LOG": "debug" }
    }
  ]
}
```

Set a breakpoint by clicking left of a line number, press **F5**.

For the **frontend**, use the browser devtools (F12): Sources → set breakpoints
in the generated `.wasm` (with debug symbols in a dev build), Console for logs,
Network for `/api` calls.

### 5. Test the API without a browser

```sh
# a filled-in recipe for a guided host
curl -s -X POST http://127.0.0.1:3000/api/cloud-init \
  -H 'content-type: application/json' \
  -d '{"provider":"euronodes","mode":"drive","domain":"cloud.example.eu","email":"me@example.eu"}'

# a pretend one-click deploy (needs ACW_ALLOW_DEMO=1), then poll it with the returned job_id
curl -s -X POST http://127.0.0.1:3000/api/deploy \
  -H 'content-type: application/json' \
  -d '{"provider":"hetzner","mode":"drive","domain":"","skip_domain":true,"api_token":"demo"}'
curl -s http://127.0.0.1:3000/api/deploy/<job_id>
```

### 6. Tests

```sh
cargo test           # unit + integration tests
cargo test -p types  # one crate only
```

## License

MIT OR Apache-2.0, like artcraftCloud.
