use super::*;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use tower::ServiceExt;

fn config() -> Config {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Config {
        static_dir: root.join("crates/site/static"),
        wizard_dir: root.join("crates/wizard/dist-does-not-exist"),
        hetzner_api: "http://127.0.0.1:9".into(),
        allow_demo: true,
        trust_proxy: false,
    }
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, String) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(json) => {
            req = req.header("content-type", "application/json");
            Body::from(json.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn pages_are_server_rendered_html() {
    let app = app(config());
    for (path, needle) in [
        ("/", "Your European server."),
        ("/apps", "WordCraft"),
        ("/hosts", "Hetzner Cloud"),
        ("/guide", "Caddy"),
    ] {
        let (status, html) = call(&app, "GET", path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(html.starts_with("<!DOCTYPE html>"), "{path}");
        assert!(html.contains(needle), "{path} should contain {needle}");
        assert!(html.contains("<link rel=\"stylesheet\" href=\"/assets/site.css\">"));
        assert!(!html.contains(".wasm"), "{path} must not load Wasm");
        assert!(
            html.contains("https://github.com/gheiler/artcraft-cloud/issues/new/choose"),
            "{path} needs the bug report link"
        );
    }
    let (status, html) = call(&app, "GET", "/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(html.contains("That page drifted off"));
}

#[tokio::test]
async fn static_files_robots_and_sitemap() {
    let app = app(config());
    let (status, css) = call(&app, "GET", "/assets/site.css", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(css.contains("--primary"));
    assert_eq!(
        call(&app, "GET", "/favicon.svg", None).await.0,
        StatusCode::OK
    );
    assert!(call(&app, "GET", "/robots.txt", None)
        .await
        .1
        .contains("Disallow: /api/"));
    assert!(call(&app, "GET", "/sitemap.xml", None)
        .await
        .1
        .contains("https://artcraftcloud.com/hosts"));
    // No wizard build in tests: a clear 503 instead of a blank page.
    assert_eq!(
        call(&app, "GET", "/deploy", None).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

fn request(provider: &str, domain: &str, token: &str) -> serde_json::Value {
    serde_json::json!({
        "provider": provider, "mode": "drive_mail", "domain": domain,
        "email": "me@example.eu", "api_token": token, "skip_domain": domain.is_empty(),
    })
}

#[tokio::test]
async fn cloud_init_recipe_is_filled_in_and_validated() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/cloud-init",
        Some(request("euronodes", "cloud.example.eu", "")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let recipe: CloudInitRecipe = serde_json::from_str(&body).unwrap();
    assert!(recipe
        .yaml
        .contains("      ARTCRAFT_DOMAIN=cloud.example.eu\n"));
    assert!(recipe.yaml.contains("      ARTCRAFT_MAIL=1\n"));
    assert_eq!(recipe.url.as_deref(), Some("https://cloud.example.eu"));

    let (status, body) = call(
        &app,
        "POST",
        "/api/cloud-init",
        Some(request("euronodes", "", "")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let recipe: CloudInitRecipe = serde_json::from_str(&body).unwrap();
    assert!(recipe.yaml.contains("      ARTCRAFT_DOMAIN=\n"));
    assert_eq!(recipe.url, None);

    let (status, body) = call(
        &app,
        "POST",
        "/api/cloud-init",
        Some(request("euronodes", "bad domain", "")),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("does not look like a domain"));
}

#[tokio::test]
async fn deploy_checks_host_and_token_then_runs_the_demo() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/deploy",
        Some(request("euronodes", "cloud.example.eu", "x")),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("not automated yet"));
    let (status, _) = call(
        &app,
        "POST",
        "/api/deploy",
        Some(request("hetzner", "cloud.example.eu", "")),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = call(
        &app,
        "POST",
        "/api/deploy",
        Some(request("hetzner", "", "demo")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let accepted: DeployAccepted = serde_json::from_str(&body).unwrap();
    let mut last = None;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, body) = call(
            &app,
            "GET",
            &format!("/api/deploy/{}", accepted.job_id),
            None,
        )
        .await;
        let s: types::JobStatus = serde_json::from_str(&body).unwrap();
        if s.status == "installing" {
            last = Some(s);
            break;
        }
    }
    let s = last.expect("demo reaches installing");
    assert_eq!(s.url.as_deref(), Some("https://203-0-113-10.sslip.io"));
    assert_eq!(s.admin_password.as_ref().map(|p| p.len()), Some(24));
    assert_eq!(
        call(&app, "GET", "/api/deploy/unknown", None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_failed_hetzner_call_marks_the_job_failed() {
    // hetzner_api points at a closed port.
    let app = app(config());
    let (_, body) = call(
        &app,
        "POST",
        "/api/deploy",
        Some(request("hetzner", "cloud.example.eu", "real-token")),
    )
    .await;
    let accepted: DeployAccepted = serde_json::from_str(&body).unwrap();
    let mut status = String::new();
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, body) = call(
            &app,
            "GET",
            &format!("/api/deploy/{}", accepted.job_id),
            None,
        )
        .await;
        let s: types::JobStatus = serde_json::from_str(&body).unwrap();
        status = s.status;
        if status == "failed" {
            assert!(s.detail.unwrap().contains("Could not reach Hetzner"));
            break;
        }
    }
    assert_eq!(status, "failed");
}

#[test]
fn year_is_plausible() {
    assert!((2025..2100).contains(&year()));
}

#[tokio::test]
async fn verify_api_validates_and_rate_limits() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/verify",
        Some(serde_json::json!({ "domain": "example.eu", "ipv4": "10.0.0.5" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("not a public address"), "{body}");
    let (status, _) = call(
        &app,
        "POST",
        "/api/verify",
        Some(serde_json::json!({ "nope": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // 12 per minute per client; two used above.
    for _ in 0..10 {
        let (status, _) = call(
            &app,
            "POST",
            "/api/verify",
            Some(serde_json::json!({ "ipv4": "127.0.0.1" })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, body) = call(
        &app,
        "POST",
        "/api/verify",
        Some(serde_json::json!({ "ipv4": "127.0.0.1" })),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
}

#[tokio::test]
async fn verify_api_demo_mode() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/verify",
        Some(serde_json::json!({ "domain": "ready.example.eu", "ipv4": "203.0.113.10", "mail": true, "dkim_selector": "202611e" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let report: types::VerifyReport = serde_json::from_str(&body).unwrap();
    assert!(report.ready, "{report:#?}");
    let (_, body) = call(
        &app,
        "POST",
        "/api/verify",
        Some(serde_json::json!({ "domain": "cloud.example.eu", "ipv4": "203.0.113.10", "mail": true })),
    )
    .await;
    let report: types::VerifyReport = serde_json::from_str(&body).unwrap();
    assert!(!report.ready);
}

#[tokio::test]
async fn dns_records_api_uses_the_zone() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/dns-records",
        Some(serde_json::json!({ "domain": "Cloud.Example.co.uk", "mail": true, "ip": "203.0.113.10" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan: types::DnsPlan = serde_json::from_str(&body).unwrap();
    assert_eq!(plan.zone, "example.co.uk");
    let mx = plan.records.iter().find(|r| r.kind == "MX").unwrap();
    assert_eq!(
        (mx.name.as_str(), mx.full_name.as_str()),
        ("cloud", "cloud.example.co.uk.")
    );
    assert!(plan.note.contains("cloud.example.co.uk.example.co.uk"));
    let (status, _) = call(
        &app,
        "POST",
        "/api/dns-records",
        Some(serde_json::json!({ "domain": "nope", "mail": true })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn dns_records_api_accepts_apex_drive_only_and_a_typed_url() {
    let app = app(config());
    let (status, body) = call(
        &app,
        "POST",
        "/api/dns-records",
        Some(serde_json::json!({ "domain": "artcraftcloud.com", "mail": false, "ip": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan: types::DnsPlan = serde_json::from_str(&body).unwrap();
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

    let (status, body) = call(
        &app,
        "POST",
        "/api/dns-records",
        Some(serde_json::json!({ "domain": "https://artcraftcloud.com/", "mail": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan: types::DnsPlan = serde_json::from_str(&body).unwrap();
    assert_eq!(plan.host, "artcraftcloud.com");
    assert_eq!(plan.records[0].name, "@");
    assert_eq!(plan.records[0].value, "<server IPv4>");
}

/// A fake Hetzner for a whole one-click run: SSH keys, server create and status.
async fn fake_hetzner() -> (
    String,
    std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
) {
    use axum::routing::{get, post};
    use std::sync::{Arc, Mutex};
    let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    let app = Router::new()
        .route(
            "/ssh_keys",
            get(|| async { Json(serde_json::json!({"ssh_keys": [], "meta": {"pagination": {"next_page": null}}})) })
                .post(|State(seen): State<Arc<Mutex<Vec<serde_json::Value>>>>, Json(b): Json<serde_json::Value>| async move {
                    seen.lock().unwrap().push(serde_json::json!({"ssh_key_post": b}));
                    (StatusCode::CREATED, Json(serde_json::json!({"ssh_key": {"id": 77, "public_key": "x"}})))
                }),
        )
        .route(
            "/servers",
            post(|State(seen): State<Arc<Mutex<Vec<serde_json::Value>>>>, Json(b): Json<serde_json::Value>| async move {
                if b["user_data"].as_str().is_some_and(|u| u.len() > providers::hetzner::MAX_USER_DATA_BYTES) {
                    return (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(serde_json::json!({
                            "error": {
                                "code": "invalid_input",
                                "message": "invalid input in field 'user_data'"
                            }
                        })),
                    );
                }
                seen.lock().unwrap().push(b);
                (StatusCode::CREATED, Json(serde_json::json!({
                    "server": {"id": 5, "status": "initializing", "public_net": {"ipv4": {"ip": "203.0.113.20"}}},
                    "root_password": null
                })))
            }),
        )
        .route(
            "/servers/{id}",
            get(|| async { Json(serde_json::json!({"server": {"id": 5, "status": "running", "public_net": {"ipv4": {"ip": "203.0.113.20"}}}})) }),
        )
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), seen)
}

#[tokio::test]
async fn one_click_with_an_ssh_key_uploads_it_and_uses_it() {
    let (api, seen) = fake_hetzner().await;
    let app = app(Config {
        hetzner_api: api,
        ..config()
    });
    let key = format!(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{} gh@mac",
        "k".repeat(43)
    );

    let mut bad = request("hetzner", "", "tok");
    bad["ssh_key"] = "-----BEGIN OPENSSH PRIVATE KEY-----".into();
    let (status, body) = call(&app, "POST", "/api/deploy", Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("private key"), "{body}");

    let mut req = request("hetzner", "", "tok");
    req["ssh_key"] = format!("  {key}\n").into();
    let (status, body) = call(&app, "POST", "/api/deploy", Some(req)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let accepted: DeployAccepted = serde_json::from_str(&body).unwrap();
    let mut done = None;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, body) = call(
            &app,
            "GET",
            &format!("/api/deploy/{}", accepted.job_id),
            None,
        )
        .await;
        let s: types::JobStatus = serde_json::from_str(&body).unwrap();
        assert_ne!(s.status, "failed", "{:?}", s.detail);
        if s.status == "installing" {
            done = Some(s);
            break;
        }
    }
    let s = done.expect("reaches installing");
    assert_eq!(s.ip.as_deref(), Some("203.0.113.20"));
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0]["ssh_key_post"]["public_key"],
        serde_json::Value::from(key)
    );
    assert_eq!(seen[1]["ssh_keys"], serde_json::json!([77]));
    let user_data = seen[1]["user_data"].as_str().unwrap();
    assert!(
        user_data.len() <= providers::hetzner::MAX_USER_DATA_BYTES,
        "user_data was {} bytes",
        user_data.len()
    );
    assert!(user_data.contains("encoding: gz+b64"));
}

#[test]
fn guide_backups_name_the_mail_volumes_the_recipe_uses() {
    // The guide's mail backup leans on these lines of the recipe; if they change, fix the guide.
    let recipe = crate::cloud_init::TEMPLATE;
    for line in [
        "container_name: artcraft-mail",
        "- stalwart-data:/var/lib/stalwart",
        "- stalwart-config:/etc/stalwart",
    ] {
        assert!(recipe.contains(line), "recipe lost {line:?}");
    }
    // No top-level Compose `name:`, so the volumes get the directory's prefix, artcraft_.
    assert!(
        !recipe.contains("\n      name:"),
        "recipe sets a Compose project name"
    );
    let guide = site::render_page(site::Page::Guide, 2026);
    for text in [
        "artcraft_stalwart-data",
        "--volumes-from artcraft-mail",
        "-C / var/lib/stalwart etc/stalwart",
    ] {
        assert!(guide.contains(text), "guide lost {text:?}");
    }
}
