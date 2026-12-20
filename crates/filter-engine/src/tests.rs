use std::convert::Infallible;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use contracts::{
    AppConfig, FilterEngine, FilterListEntry, FilterListFormat, FilterRequest, ResourceType,
    UserRule, UserRuleKind,
};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::header::{ETAG, IF_NONE_MATCH};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::{build_filter_engine, AdblockFilterEngine, BasicFilterEngine, PeriodicListUpdater, ENGINE_NAME};

fn req(host: &str) -> FilterRequest {
    FilterRequest {
        url: format!("https://{host}/banner.js"),
        host: host.to_string(),
        source_url: Some("https://publisher.example/article".to_string()),
        resource_type: ResourceType::Script,
    }
}

fn req_with(
    url: &str,
    host: &str,
    source_url: Option<&str>,
    resource_type: ResourceType,
) -> FilterRequest {
    FilterRequest {
        url: url.to_string(),
        host: host.to_string(),
        source_url: source_url.map(|s| s.to_string()),
        resource_type,
    }
}

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("netshield-fe-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn basic_filter_engine_backward_compatibility() {
    let rules = r#"
        ! Comment
        # Hosts comment
        0.0.0.0 tracker.local.test
        127.0.0.1 localhost
        ||ads.site.test^
        @@||ok.ads.site.test^
        ||always.blocked.test^
    "#;
    let engine = BasicFilterEngine::from_rules_text(rules, true);

    assert!(engine.evaluate(&req("tracker.local.test")).is_blocked());
    assert!(!engine.evaluate(&req("localhost")).is_blocked());
    assert!(engine.evaluate(&req("ads.site.test")).is_blocked());
    assert!(engine.evaluate(&req("sub.ads.site.test")).is_blocked());
    assert!(!engine.evaluate(&req("ok.ads.site.test")).is_blocked());
    assert!(engine.evaluate(&req("always.blocked.test")).is_blocked());
}

#[test]
fn builtin_starter_ruleset_blocks_immediately_offline() {
    let dir = make_temp_dir("starter");
    let config = AppConfig::default();
    let engine = build_filter_engine(&config, &dir).unwrap();

    let stats = engine.stats();
    assert_eq!(stats.engine_name, ENGINE_NAME);
    assert!(stats.cosmetic_enabled);
    assert!(stats.active_rules >= 8);

    for blocked in [
        "doubleclick.net",
        "ad.doubleclick.net",
        "googlesyndication.com",
        "pagead2.googlesyndication.com",
        "googleadservices.com",
        "adservice.google.com",
        "ads.example.test",
        "tracker.example.test",
        "telemetry.example.test",
    ] {
        let decision = engine.evaluate(&req(blocked));
        assert!(
            decision.is_blocked(),
            "Expected starter ruleset to block {blocked}, got {decision:?}"
        );
        assert_eq!(decision.list_id.as_deref(), Some("builtin-starter"));
    }

    let allowed = engine.evaluate(&req("allowed-ads.example.test"));
    assert!(!allowed.is_blocked());
    assert!(!engine.evaluate(&req("clean.example.org")).is_blocked());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn easylist_hosts_ublock_and_exception_precedence() {
    let rules = r#"
        [Adblock Plus 2.0]
        ! EasyList / EasyPrivacy / uBlock / Hosts combined test
        # Hosts comment line
        0.0.0.0 hosts-tracker.example.test multi-ad.example.test # inline comment
        127.0.0.1 localhost
        127.0.0.1 localhost.localdomain
        0.0.0.0 broadcasthost
        ||easylist-ad.example.test^
        @@||safe.easylist-ad.example.test^
        ||thirdparty-only.example.test^$third-party
        ||script-only.example.test^$script
        /ads/promo-banner.js
        ||important-ad.example.test^$important
        @@||important-ad.example.test^
    "#;

    let engine = AdblockFilterEngine::from_rules_text(rules, true).unwrap();

    // Hosts entries (including multi-domain line) are blocked; localhost variants are NOT blocked
    assert!(engine.evaluate(&req("hosts-tracker.example.test")).is_blocked());
    assert!(engine.evaluate(&req("multi-ad.example.test")).is_blocked());
    assert!(!engine.evaluate(&req("localhost")).is_blocked());
    assert!(!engine.evaluate(&req("localhost.localdomain")).is_blocked());
    assert!(!engine.evaluate(&req("broadcasthost")).is_blocked());

    // EasyList domain rule + exception precedence
    assert!(engine.evaluate(&req("easylist-ad.example.test")).is_blocked());
    assert!(engine.evaluate(&req("cdn.easylist-ad.example.test")).is_blocked());
    let exc = engine.evaluate(&req("safe.easylist-ad.example.test"));
    assert!(!exc.is_blocked(), "Exception must beat block rule");
    assert!(exc.matched_rule.is_some());

    // Third-party modifier
    assert!(engine
        .evaluate(&req_with(
            "https://thirdparty-only.example.test/t.js",
            "thirdparty-only.example.test",
            Some("https://news.example.org/"),
            ResourceType::Script,
        ))
        .is_blocked());
    assert!(!engine
        .evaluate(&req_with(
            "https://thirdparty-only.example.test/t.js",
            "thirdparty-only.example.test",
            Some("https://thirdparty-only.example.test/page"),
            ResourceType::Script,
        ))
        .is_blocked());

    // Resource type modifier ($script)
    assert!(engine
        .evaluate(&req_with(
            "https://script-only.example.test/app.js",
            "script-only.example.test",
            Some("https://news.example.org/"),
            ResourceType::Script,
        ))
        .is_blocked());
    assert!(!engine
        .evaluate(&req_with(
            "https://script-only.example.test/logo.png",
            "script-only.example.test",
            Some("https://news.example.org/"),
            ResourceType::Image,
        ))
        .is_blocked());

    // Path substring rule
    assert!(engine
        .evaluate(&req_with(
            "https://content.example.org/ads/promo-banner.js",
            "content.example.org",
            Some("https://content.example.org/"),
            ResourceType::Script,
        ))
        .is_blocked());

    // uBlock $important beats exception inside filter lists
    assert!(engine.evaluate(&req("important-ad.example.test")).is_blocked());
}

#[test]
fn strict_user_rule_precedence_hierarchy() {
    let rules = r#"
        ||list-blocked.example.test^
        ||list-excepted.example.test^
        @@||list-excepted.example.test^
        ||override-all.example.test^
    "#;
    let engine = AdblockFilterEngine::from_rules_text(rules, true).unwrap();

    // Baseline before user rules
    assert!(engine.evaluate(&req("list-blocked.example.test")).is_blocked());
    assert!(!engine.evaluate(&req("list-excepted.example.test")).is_blocked());

    engine
        .set_user_rules(vec![
            // 1. AllowDomain beats BlockDomain, CustomAdblock, and FilterList
            UserRule {
                id: "allow-top".into(),
                kind: UserRuleKind::AllowDomain,
                value: "override-all.example.test".into(),
                enabled: true,
                note: None,
            },
            UserRule {
                id: "block-same".into(),
                kind: UserRuleKind::BlockDomain,
                value: "override-all.example.test".into(),
                enabled: true,
                note: None,
            },
            UserRule {
                id: "custom-block-same".into(),
                kind: UserRuleKind::CustomAdblock,
                value: "||override-all.example.test^$important".into(),
                enabled: true,
                note: None,
            },
            // 2. BlockDomain beats CustomAdblock exception AND list exception
            UserRule {
                id: "block-beats-custom-exc".into(),
                kind: UserRuleKind::BlockDomain,
                value: "block-wins.example.test".into(),
                enabled: true,
                note: None,
            },
            UserRule {
                id: "custom-exc-loses".into(),
                kind: UserRuleKind::CustomAdblock,
                value: "@@||block-wins.example.test^".into(),
                enabled: true,
                note: None,
            },
            // 3. CustomAdblock exception beats FilterList block
            UserRule {
                id: "custom-exc-beats-list".into(),
                kind: UserRuleKind::CustomAdblock,
                value: "@@||list-blocked.example.test^".into(),
                enabled: true,
                note: None,
            },
            // 4. CustomAdblock block beats FilterList exception
            UserRule {
                id: "custom-block-beats-list-exc".into(),
                kind: UserRuleKind::CustomAdblock,
                value: "||list-excepted.example.test^".into(),
                enabled: true,
                note: None,
            },
            // 5. Disabled rule must have no effect
            UserRule {
                id: "disabled-block".into(),
                kind: UserRuleKind::BlockDomain,
                value: "clean-disabled.example.test".into(),
                enabled: false,
                note: None,
            },
        ])
        .unwrap();

    // AllowDomain wins over everything (including subdomains)
    let allow_res = engine.evaluate(&req("sub.override-all.example.test"));
    assert!(!allow_res.is_blocked());
    assert_eq!(allow_res.list_id.as_deref(), Some("user-allow"));

    // BlockDomain wins over CustomAdblock exception (including subdomains)
    let block_res = engine.evaluate(&req("cdn.block-wins.example.test"));
    assert!(block_res.is_blocked());
    assert_eq!(block_res.list_id.as_deref(), Some("user-block"));

    // CustomAdblock exception beats FilterList block
    let custom_allow = engine.evaluate(&req("list-blocked.example.test"));
    assert!(!custom_allow.is_blocked());
    assert_eq!(custom_allow.list_id.as_deref(), Some("user-custom"));

    // CustomAdblock block beats FilterList exception
    let custom_block = engine.evaluate(&req("list-excepted.example.test"));
    assert!(custom_block.is_blocked());
    assert_eq!(custom_block.list_id.as_deref(), Some("user-custom"));

    // Disabled user rule ignored
    assert!(!engine.evaluate(&req("clean-disabled.example.test")).is_blocked());
}

struct MockListServerState {
    adblock_etag: String,
    adblock_body: String,
    hosts_etag: String,
    hosts_body: String,
}

async fn start_mock_list_server(
    state: Arc<Mutex<MockListServerState>>,
) -> (u16, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits_200 = Arc::new(AtomicUsize::new(0));
    let hits_304 = Arc::new(AtomicUsize::new(0));
    let h200 = Arc::clone(&hits_200);
    let h304 = Arc::clone(&hits_304);

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let state = Arc::clone(&state);
            let h200 = Arc::clone(&h200);
            let h304 = Arc::clone(&h304);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let state = Arc::clone(&state);
                    let h200 = Arc::clone(&h200);
                    let h304 = Arc::clone(&h304);
                    async move {
                        let path = req.uri().path().to_string();
                        let inm = req
                            .headers()
                            .get(IF_NONE_MATCH)
                            .and_then(|v| v.to_str().ok())
                            .map(|s| s.to_string());

                        if path == "/fail.txt" {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                                    .body(Full::new(Bytes::from_static(b"server error")))
                                    .unwrap(),
                            );
                        }

                        let (etag, body) = {
                            let guard = state.lock().unwrap();
                            if path == "/easylist.txt" {
                                (guard.adblock_etag.clone(), guard.adblock_body.clone())
                            } else if path == "/hosts.txt" {
                                (guard.hosts_etag.clone(), guard.hosts_body.clone())
                            } else {
                                return Ok(Response::builder()
                                    .status(StatusCode::NOT_FOUND)
                                    .body(Full::new(Bytes::new()))
                                    .unwrap());
                            }
                        };

                        if inm.as_deref() == Some(etag.as_str()) {
                            h304.fetch_add(1, Ordering::SeqCst);
                            return Ok(Response::builder()
                                .status(StatusCode::NOT_MODIFIED)
                                .header(ETAG, etag)
                                .body(Full::new(Bytes::new()))
                                .unwrap());
                        }

                        h200.fetch_add(1, Ordering::SeqCst);
                        Ok(Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "text/plain; charset=utf-8")
                            .header(ETAG, etag)
                            .body(Full::new(Bytes::from(body)))
                            .unwrap())
                    }
                });
                let _ = http1::Builder::new().serve_connection(io, svc).await;
            });
        }
    });

    (port, hits_200, hits_304)
}

#[tokio::test]
async fn list_updater_etag_304_atomic_cache_and_hot_reload() {
    let dir = make_temp_dir("updater");
    let server_state = Arc::new(Mutex::new(MockListServerState {
        adblock_etag: "\"v1-adblock\"".to_string(),
        adblock_body: "! Mock EasyList v1\n||mock-ad-v1.example.test^\nexample.com##.v1-ad\n"
            .to_string(),
        hosts_etag: "\"v1-hosts\"".to_string(),
        hosts_body: "# Mock Hosts v1\n0.0.0.0 mock-hosts-v1.example.test\n".to_string(),
    }));

    let (port, hits_200, hits_304) = start_mock_list_server(Arc::clone(&server_state)).await;

    let mut lists = vec![
        FilterListEntry {
            id: "mock-easylist".into(),
            name: "Mock EasyList".into(),
            url: format!("http://127.0.0.1:{port}/easylist.txt"),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: false,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "mock-hosts".into(),
            name: "Mock Hosts".into(),
            url: format!("http://127.0.0.1:{port}/hosts.txt"),
            format: FilterListFormat::Hosts,
            enabled: true,
            builtin: false,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "mock-failing".into(),
            name: "Mock Failing".into(),
            url: format!("http://127.0.0.1:{port}/fail.txt"),
            format: FilterListFormat::Auto,
            enabled: true,
            builtin: false,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "mock-disabled".into(),
            name: "Mock Disabled".into(),
            url: format!("http://127.0.0.1:{port}/fail.txt"),
            format: FilterListFormat::Auto,
            enabled: false,
            builtin: false,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
    ];

    let mut config = AppConfig {
        filter_lists: lists.clone(),
        ..Default::default()
    };
    let engine = build_filter_engine(&config, &dir).unwrap();

    // Before first download: mock domains are not blocked yet
    assert!(!engine.evaluate(&req("mock-ad-v1.example.test")).is_blocked());
    assert!(!engine.evaluate(&req("mock-hosts-v1.example.test")).is_blocked());

    // 1. First update: downloads both enabled lists, records error on failing list, skips disabled
    let report1 = engine.update_lists_now(&mut lists).await.unwrap();
    assert_eq!(report1.items.len(), 3);
    assert!(report1.items[0].updated && !report1.items[0].not_modified);
    assert!(report1.items[0].error.is_none());
    assert_eq!(report1.items[0].rule_count, 2);
    assert!(report1.items[1].updated && !report1.items[1].not_modified);
    assert_eq!(report1.items[1].rule_count, 1);
    assert!(report1.items[2].error.is_some());

    assert_eq!(lists[0].etag.as_deref(), Some("\"v1-adblock\""));
    assert!(lists[0].last_updated.is_some());
    assert!(lists[0].last_error.is_none());
    assert_eq!(lists[1].etag.as_deref(), Some("\"v1-hosts\""));
    assert!(lists[2].last_error.is_some());
    assert!(lists[3].last_error.is_none());
    assert_eq!(hits_200.load(Ordering::SeqCst), 2);
    assert_eq!(hits_304.load(Ordering::SeqCst), 0);

    // Cached files exist on disk under <data_dir>/lists/<id>.txt
    assert!(dir.join("lists").join("mock-easylist.txt").is_file());
    assert!(dir.join("lists").join("mock-easylist.meta.json").is_file());
    assert!(dir.join("lists").join("mock-hosts.txt").is_file());

    // Engine hot-reloaded immediately
    let dec_ad = engine.evaluate(&req("mock-ad-v1.example.test"));
    assert!(dec_ad.is_blocked());
    assert_eq!(dec_ad.list_id.as_deref(), Some("mock-easylist"));

    let dec_hosts = engine.evaluate(&req("mock-hosts-v1.example.test"));
    assert!(dec_hosts.is_blocked());
    assert_eq!(dec_hosts.list_id.as_deref(), Some("mock-hosts"));

    // 2. Second update with unchanged ETags -> 304 Not Modified
    let report2 = engine.update_lists_now(&mut lists).await.unwrap();
    assert!(!report2.items[0].updated && report2.items[0].not_modified);
    assert!(!report2.items[1].updated && report2.items[1].not_modified);
    assert_eq!(hits_200.load(Ordering::SeqCst), 2);
    assert_eq!(hits_304.load(Ordering::SeqCst), 2);
    assert!(engine.evaluate(&req("mock-ad-v1.example.test")).is_blocked());

    // 3. Server publishes v2 with rotated rules -> 200 OK & hot-reload replaces old rules
    {
        let mut guard = server_state.lock().unwrap();
        guard.adblock_etag = "\"v2-adblock\"".to_string();
        guard.adblock_body = "! Mock EasyList v2\n||mock-ad-v2.example.test^\n".to_string();
    }
    let report3 = engine.update_lists_now(&mut lists).await.unwrap();
    assert!(report3.items[0].updated && !report3.items[0].not_modified);
    assert!(!report3.items[1].updated && report3.items[1].not_modified);
    assert_eq!(lists[0].etag.as_deref(), Some("\"v2-adblock\""));
    assert!(!engine.evaluate(&req("mock-ad-v1.example.test")).is_blocked());
    assert!(engine.evaluate(&req("mock-ad-v2.example.test")).is_blocked());

    // 4. Fresh engine built against the same data_dir loads cached lists offline immediately
    config.filter_lists = lists.clone();
    let offline_engine = build_filter_engine(&config, &dir).unwrap();
    assert!(offline_engine.evaluate(&req("mock-ad-v2.example.test")).is_blocked());
    assert!(offline_engine.evaluate(&req("mock-hosts-v1.example.test")).is_blocked());

    // 5. Disabling a list and calling reload_lists stops blocking its rules
    lists[1].enabled = false;
    let stats_after = engine.reload_lists(&lists).await.unwrap();
    assert_eq!(stats_after.engine_name, ENGINE_NAME);
    assert_eq!(stats_after.active_lists, 2);
    assert!(!engine.evaluate(&req("mock-hosts-v1.example.test")).is_blocked());
    assert!(engine.evaluate(&req("mock-ad-v2.example.test")).is_blocked());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cosmetic_html_injection_plain_and_fallback_body() {
    let rules = r#"
        example.com##.promo-banner
        ##.generic-ad-slot
        ###sponsored-widget
        example.com#@#.excepted-ad
        ##.excepted-ad
    "#;
    let engine = AdblockFilterEngine::from_rules_text(rules, true).unwrap();

    // 1. Standard HTML with <head>
    let html = r#"<!doctype html><html><head><title>Test</title></head><body><div class="generic-ad-slot">Ad</div><div id="sponsored-widget">Sponsor</div><div class="excepted-ad">Keep</div><div class="promo-banner">Promo</div></body></html>"#;
    let res = engine.transform_html(
        "https://example.com/page",
        "text/html; charset=utf-8",
        None,
        html.as_bytes().to_vec(),
    );

    assert!(res.modified);
    assert!(!res.content_encoding_stripped);
    assert_eq!(res.injected_selectors, 3);
    let out = String::from_utf8(res.body).unwrap();
    assert!(out.contains(r#"<style data-netshield-cosmetic="1">"#));
    assert!(out.contains(".promo-banner"));
    assert!(out.contains(".generic-ad-slot"));
    assert!(out.contains("#sponsored-widget"));
    assert!(out.contains("{display:none!important;}"));
    assert!(!out.contains(".excepted-ad"), "Cosmetic exception must be respected");
    // Injected inside <head>, before </head>
    let style_pos = out.find(r#"<style data-netshield-cosmetic="1">"#).unwrap();
    let head_end = out.find("</head>").unwrap();
    assert!(style_pos < head_end, "Style tag should be injected into <head>");

    // 2. Fallback when HTML has no <head>, only <body>
    let body_only = r#"<html><body><div class="promo-banner">Promo</div></body></html>"#;
    let res2 = engine.transform_html(
        "https://example.com/no-head",
        "text/html",
        None,
        body_only.as_bytes().to_vec(),
    );
    assert!(res2.modified);
    let out2 = String::from_utf8(res2.body).unwrap();
    let style_pos2 = out2.find(r#"<style data-netshield-cosmetic="1">"#).unwrap();
    let body_end2 = out2.find("</body>").unwrap();
    assert!(style_pos2 < body_end2, "Fallback style tag should be injected before </body>");
}

#[test]
fn cosmetic_html_injection_gzip_deflate_brotli_and_safety_fallbacks() {
    let rules = r#"
        example.com##.hero-ad
    "#;
    let engine = AdblockFilterEngine::from_rules_text(rules, true).unwrap();
    let html = b"<html><head><title>Compressed</title></head><body><div class=\"hero-ad\">Ad</div></body></html>";

    // 1. Gzip
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(html).unwrap();
    let gz_bytes = gz.finish().unwrap();

    let gz_res = engine.transform_html(
        "https://example.com/gz",
        "text/html; charset=utf-8",
        Some("gzip"),
        gz_bytes,
    );
    assert!(gz_res.modified);
    assert!(gz_res.content_encoding_stripped);
    assert_eq!(gz_res.injected_selectors, 1);
    let gz_out = String::from_utf8(gz_res.body).unwrap();
    assert!(gz_out.contains(r#"<style data-netshield-cosmetic="1">.hero-ad{display:none!important;}</style></head>"#));

    // 2. Deflate (zlib wrapped)
    let mut zl = ZlibEncoder::new(Vec::new(), Compression::default());
    zl.write_all(html).unwrap();
    let zl_bytes = zl.finish().unwrap();
    let zl_res = engine.transform_html(
        "https://example.com/deflate",
        "text/html",
        Some("deflate"),
        zl_bytes,
    );
    assert!(zl_res.modified);
    assert!(zl_res.content_encoding_stripped);

    // 3. Deflate (raw RFC 1951)
    let mut raw_def = DeflateEncoder::new(Vec::new(), Compression::default());
    raw_def.write_all(html).unwrap();
    let raw_def_bytes = raw_def.finish().unwrap();
    let raw_def_res = engine.transform_html(
        "https://example.com/raw-deflate",
        "text/html",
        Some("deflate"),
        raw_def_bytes,
    );
    assert!(raw_def_res.modified);
    assert!(raw_def_res.content_encoding_stripped);

    // 4. Brotli
    let mut br_bytes = Vec::new();
    {
        let mut br = brotli::CompressorWriter::new(&mut br_bytes, 4096, 4, 22);
        br.write_all(html).unwrap();
    }
    let br_res = engine.transform_html(
        "https://example.com/br",
        "text/html",
        Some("br"),
        br_bytes,
    );
    assert!(br_res.modified);
    assert!(br_res.content_encoding_stripped);
    let br_out = String::from_utf8(br_res.body).unwrap();
    assert!(br_out.contains(".hero-ad{display:none!important;}"));

    // 5. Unknown encoding must NOT corrupt bytes
    let unknown_payload = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02];
    let unknown_res = engine.transform_html(
        "https://example.com/zstd",
        "text/html",
        Some("zstd"),
        unknown_payload.clone(),
    );
    assert!(!unknown_res.modified);
    assert!(!unknown_res.content_encoding_stripped);
    assert_eq!(unknown_res.body, unknown_payload);

    // 6. Corrupt gzip must NOT corrupt bytes
    let corrupt_gz = vec![0x1f, 0x8b, 0x00, 0xff, 0xfe, 0xfd];
    let corrupt_res = engine.transform_html(
        "https://example.com/bad-gz",
        "text/html",
        Some("gzip"),
        corrupt_gz.clone(),
    );
    assert!(!corrupt_res.modified);
    assert!(!corrupt_res.content_encoding_stripped);
    assert_eq!(corrupt_res.body, corrupt_gz);

    // 7. Non-HTML content type must be untouched
    let json = b"{\"html\": \"<head></head>\"}".to_vec();
    let json_res = engine.transform_html(
        "https://example.com/api",
        "application/json",
        None,
        json.clone(),
    );
    assert!(!json_res.modified);
    assert_eq!(json_res.body, json);

    // 8. Gzipped HTML with NO matching selectors stays compressed & untouched
    let mut gz_nomatch = GzEncoder::new(Vec::new(), Compression::default());
    gz_nomatch.write_all(html).unwrap();
    let gz_nomatch_bytes = gz_nomatch.finish().unwrap();
    let nomatch_res = engine.transform_html(
        "https://other-site.example.org/",
        "text/html",
        Some("gzip"),
        gz_nomatch_bytes.clone(),
    );
    assert!(!nomatch_res.modified);
    assert!(!nomatch_res.content_encoding_stripped);
    assert_eq!(nomatch_res.body, gz_nomatch_bytes);
}

#[test]
fn cosmetic_disabled_globally_and_per_domain() {
    let rules = r#"
        example.com##.banner-ad
        other.example.org##.banner-ad
    "#;
    let engine = AdblockFilterEngine::from_rules_text(rules, true).unwrap();
    let html = b"<html><head></head><body><div class=\"banner-ad\">Ad</div></body></html>";

    // Active initially on both domains
    assert!(
        engine
            .transform_html("https://example.com/", "text/html", None, html.to_vec())
            .modified
    );
    assert!(
        engine
            .transform_html("https://sub.example.com/", "text/html", None, html.to_vec())
            .modified
    );
    assert!(
        engine
            .transform_html("https://other.example.org/", "text/html", None, html.to_vec())
            .modified
    );

    // Disable per domain via UserRuleKind::DisableCosmeticDomain
    engine
        .set_user_rules(vec![
            UserRule {
                id: "no-cosmetic".into(),
                kind: UserRuleKind::DisableCosmeticDomain,
                value: "example.com".into(),
                enabled: true,
                note: None,
            },
            UserRule {
                id: "custom-cosmetic".into(),
                kind: UserRuleKind::CustomAdblock,
                value: "other.example.org##.user-custom-banner".into(),
                enabled: true,
                note: None,
            },
        ])
        .unwrap();

    // Skipped on example.com and sub.example.com
    assert!(
        !engine
            .transform_html("https://example.com/a", "text/html", None, html.to_vec())
            .modified
    );
    assert!(
        !engine
            .transform_html("https://sub.example.com/a", "text/html", None, html.to_vec())
            .modified
    );
    // Still active on other.example.org (including custom cosmetic rule!)
    let other_res = engine.transform_html(
        "https://other.example.org/a",
        "text/html",
        None,
        html.to_vec(),
    );
    assert!(other_res.modified);
    let other_html = String::from_utf8(other_res.body).unwrap();
    assert!(other_html.contains(".user-custom-banner"));

    // Global disable turns cosmetic off everywhere
    engine.set_cosmetic_enabled(false);
    assert!(!engine.stats().cosmetic_enabled);
    assert!(
        !engine
            .transform_html("https://other.example.org/a", "text/html", None, html.to_vec())
            .modified
    );

    // Re-enabling restores cosmetic on other.example.org while keeping example.com disabled
    engine.set_cosmetic_enabled(true);
    assert!(engine.stats().cosmetic_enabled);
    assert!(
        engine
            .transform_html("https://other.example.org/a", "text/html", None, html.to_vec())
            .modified
    );
    assert!(
        !engine
            .transform_html("https://example.com/a", "text/html", None, html.to_vec())
            .modified
    );
}

#[tokio::test]
async fn concurrent_evaluation_during_hot_reload_and_periodic_updater_cancel() {
    let dir = make_temp_dir("concurrent");
    let config = AppConfig::default();
    let engine = build_filter_engine(&config, &dir).unwrap();

    let eval_engine = Arc::clone(&engine);
    let reader_task = tokio::spawn(async move {
        for _ in 0..200 {
            assert!(eval_engine.evaluate(&req("doubleclick.net")).is_blocked());
            assert!(!eval_engine.evaluate(&req("allowed-ads.example.test")).is_blocked());
            tokio::task::yield_now().await;
        }
    });

    for i in 0..5 {
        engine
            .set_user_rules(vec![UserRule {
                id: format!("r-{i}"),
                kind: UserRuleKind::BlockDomain,
                value: format!("dynamic-{i}.example.test"),
                enabled: true,
                note: None,
            }])
            .unwrap();
        let _ = engine.reload_lists(&config.filter_lists).await.unwrap();
    }

    reader_task.await.unwrap();

    // Verify PeriodicListUpdater spawns and cancels cleanly without performing network IO
    let lists_arc = Arc::new(Mutex::new(Vec::<FilterListEntry>::new()));
    let updater = PeriodicListUpdater::spawn(
        Arc::clone(&engine),
        lists_arc,
        Duration::from_secs(3600),
        None,
    );
    updater.stop().await;

    let _ = std::fs::remove_dir_all(&dir);
}
