pub mod bypass;
pub mod ca;
pub mod mitm;
pub mod net;
pub mod passthrough;
pub mod win_security;
pub mod win_store;

use std::path::Path;
use std::sync::Arc;

use contracts::{
    effective_bypass_entries, AppConfig, BypassPolicy, CertAuthority, ConnectHandler,
    ContractError, TlsStack,
};

pub use bypass::DefaultBypassPolicy;
pub use ca::LocalCertAuthority;
pub use mitm::{build_default_upstream_tls_config, MitmConnectHandler};
pub use passthrough::PassthroughConnectHandler;
pub use win_store::{CaStoreBackend, InMemoryCertStore, WindowsCertStore};

/// Shared `ring`-backed `rustls::crypto::CryptoProvider` (pure Rust/C without requiring CMake/NASM on Windows).
#[allow(deprecated)]
pub(crate) fn ring_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Stabile Factory-Signatur (eingefrorener Integrationspunkt für `app-runtime`).
/// Erstellt die produktive lokale ECDSA-P256-CA, die Bypass-Policy und den `tokio-rustls` MITM-Handler.
pub fn build_tls_stack(config: &AppConfig, data_dir: &Path) -> Result<TlsStack, ContractError> {
    let local_ca = Arc::new(LocalCertAuthority::new(
        config.settings.ca_store_scope,
        data_dir.to_path_buf(),
    ));
    let bypass_policy_concrete =
        Arc::new(DefaultBypassPolicy::new(effective_bypass_entries(config)));
    let bypass_policy: Arc<dyn BypassPolicy> = bypass_policy_concrete;
    let connect_handler: Arc<dyn ConnectHandler> = Arc::new(MitmConnectHandler::new(
        Arc::clone(&local_ca),
        Arc::clone(&bypass_policy),
        config.settings.https_inspection_enabled,
    )?);
    let cert_authority: Arc<dyn CertAuthority> = local_ca;

    Ok(TlsStack {
        cert_authority,
        bypass_policy,
        connect_handler,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::convert::Infallible;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use bytes::Bytes;
    use contracts::{
        BoxedStream, BridgedHttpRequest, BridgedHttpResponse, BypassCategory, BypassEntry,
        CaStoreScope, DecryptedHttpBridge, TlsDecision,
    };
    use http_body_util::{BodyExt, Full};
    use hyper::body::Incoming;
    use hyper::service::service_fn;
    use hyper::{Request, Response, StatusCode};
    use hyper_util::rt::TokioIo;
    use rcgen::{
        CertificateParams, DistinguishedName, DnType, KeyPair, SanType, PKCS_ECDSA_P256_SHA256,
    };
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{ClientConfig, RootCertStore, ServerConfig};
    use tempfile::TempDir;
    use tokio::net::TcpListener;
    use tokio_rustls::{TlsAcceptor, TlsConnector};

    use crate::win_security::dpapi_unprotect_current_user;
    use crate::win_security::test_helpers::verify_acl_is_current_user_only;

    fn build_client_config_trusting(der_certs: &[Vec<u8>]) -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();
        for der in der_certs {
            roots
                .add(CertificateDer::from(der.clone()))
                .expect("valid test root cert");
        }
        let provider = crate::ring_crypto_provider();
        let mut cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(cfg)
    }

    async fn spawn_local_https_server(
        upstream_hits: Arc<AtomicUsize>,
    ) -> (u16, Vec<u8>, tokio::task::JoinHandle<()>) {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "127.0.0.1");
        params.subject_alt_names = vec![SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST))];
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().as_ref().to_vec();

        let provider = crate::ring_crypto_provider();
        let mut srv_cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .unwrap();
        srv_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        let acceptor = TlsAcceptor::from(Arc::new(srv_cfg));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let handle = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                let hits = Arc::clone(&upstream_hits);
                tokio::spawn(async move {
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        let service = service_fn(move |req: Request<Incoming>| {
                            let hits = Arc::clone(&hits);
                            async move {
                                hits.fetch_add(1, Ordering::SeqCst);
                                let path = req.uri().path().to_string();
                                let body = format!("upstream-ok:{path}");
                                Ok::<_, Infallible>(
                                    Response::builder()
                                        .status(StatusCode::OK)
                                        .header("content-type", "text/plain")
                                        .header("x-upstream-server", "local-test-tls")
                                        .body(Full::new(Bytes::from(body)))
                                        .unwrap(),
                                )
                            }
                        });
                        let _ = hyper::server::conn::http1::Builder::new()
                            .keep_alive(true)
                            .serve_connection(TokioIo::new(tls), service)
                            .await;
                    }
                });
            }
        });

        (port, cert_der, handle)
    }

    struct MockFilterBridge {
        seen_urls: std::sync::Mutex<Vec<String>>,
    }

    impl MockFilterBridge {
        fn new() -> Self {
            Self {
                seen_urls: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    /// Wie proxy-core: erst planen, dann die Entscheidung ausführen.
    async fn run_planned(
        handler: &MitmConnectHandler,
        host: String,
        port: u16,
        stream: BoxedStream,
        bridge: Arc<dyn DecryptedHttpBridge>,
    ) -> Result<(), ContractError> {
        let decision = handler.plan(&host, port);
        handler
            .handle_connect(host, port, stream, decision, bridge)
            .await
    }

    #[async_trait]
    impl DecryptedHttpBridge for MockFilterBridge {
        async fn handle_decrypted_request(
            &self,
            req: BridgedHttpRequest,
        ) -> Result<BridgedHttpResponse, ContractError> {
            self.seen_urls.lock().unwrap().push(req.url.clone());
            if req.url.contains("/ads/") {
                return Ok(BridgedHttpResponse {
                    status: 403,
                    headers: vec![
                        (
                            "content-type".to_string(),
                            "text/plain; charset=utf-8".to_string(),
                        ),
                        ("x-netshield-blocked".to_string(), "1".to_string()),
                    ],
                    body: b"Blocked by Nopane".to_vec(),
                });
            }
            Ok(BridgedHttpResponse {
                status: 100,
                headers: Vec::new(),
                body: Vec::new(),
            })
        }
    }

    #[tokio::test]
    async fn ca_generation_dpapi_roundtrip_acl_hardening_and_reload() {
        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            Arc::clone(&store) as Arc<dyn CaStoreBackend>,
        );

        let initial = ca.status();
        assert!(!initial.initialized);
        assert!(!initial.installed_in_store);
        assert!(initial.requires_uac_for_store_ops);
        assert_eq!(initial.store_scope, CaStoreScope::LocalMachineRoot);

        // First init generates ECDSA P-256 Root CA + DPAPI-encrypted key + hardened NTFS ACL
        let status = ca.ensure_initialized().await.unwrap();
        assert!(status.initialized);
        assert!(!status.installed_in_store);
        let thumbprint = status.thumbprint_sha256.clone().unwrap();
        assert_eq!(thumbprint.len(), 64);
        assert!(status.not_after.unwrap() > chrono::Utc::now());

        assert!(ca.cer_path().exists());
        assert!(ca.pem_path().exists());
        assert!(ca.key_path().exists());

        // Verify DPAPI ciphertext does NOT contain plaintext PEM and decrypts cleanly
        let encrypted_key = std::fs::read(ca.key_path()).unwrap();
        assert!(
            !String::from_utf8_lossy(&encrypted_key).contains("BEGIN PRIVATE KEY"),
            "Private key must be DPAPI-encrypted on disk"
        );
        let decrypted = dpapi_unprotect_current_user(&encrypted_key).unwrap();
        let decrypted_str = String::from_utf8(decrypted).unwrap();
        assert!(decrypted_str.contains("BEGIN PRIVATE KEY"));

        // Verify NTFS ACL on private key file: protected DACL (no inheritance), ONLY current user SID
        let (dacl_protected, ace_count, all_current_user) =
            verify_acl_is_current_user_only(&ca.key_path()).unwrap();
        assert!(
            dacl_protected,
            "NTFS DACL inheritance must be disabled (SE_DACL_PROTECTED)"
        );
        assert_eq!(ace_count, 1, "Only 1 ACE (current user SID) should exist");
        assert!(
            all_current_user,
            "The sole ACE must belong to the current user SID"
        );

        // Verify mock store install/uninstall lifecycle (never mutating real Windows store)
        let installed_status = ca.install_to_windows_store().await.unwrap();
        assert!(installed_status.installed_in_store);
        let uninstalled_status = ca.uninstall_from_windows_store().await.unwrap();
        assert!(!uninstalled_status.installed_in_store);

        let orig_der = ca.root_cert_der().unwrap();
        drop(ca);

        // Reload from disk in a fresh LocalCertAuthority instance (simulating app restart)
        let reloaded = LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        );
        let reloaded_status = reloaded.status();
        assert!(reloaded_status.initialized);
        assert_eq!(reloaded_status.thumbprint_sha256.unwrap(), thumbprint);
        assert_eq!(reloaded.root_cert_der().unwrap(), orig_der);
    }

    /// Nutzer, die von NetShieldWin kommen, behalten ihr installiertes Zertifikat.
    #[tokio::test]
    async fn ca_created_under_the_old_name_is_reused() {
        use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};

        let tmp = TempDir::new().unwrap();
        let open = || {
            LocalCertAuthority::with_store_backend(
                CaStoreScope::LocalMachineRoot,
                tmp.path().to_path_buf(),
                Arc::new(InMemoryCertStore::new()),
            )
        };
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::default();
        params
            .distinguished_name
            .push(DnType::CommonName, "NetShieldWin Local Root CA");
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        let old = params.self_signed(&key).unwrap();
        let encrypted =
            crate::win_security::dpapi_protect_current_user(key.serialize_pem().as_bytes(), "NetShieldWin").unwrap();
        let ca = open();
        std::fs::create_dir_all(ca.ca_dir()).unwrap();
        std::fs::write(ca.cer_path(), old.der()).unwrap();
        std::fs::write(ca.key_path(), encrypted).unwrap();

        let ca = open();
        let status = ca.ensure_initialized().await.unwrap();
        assert!(status.subject.contains("NetShieldWin Local Root CA"));
        assert_eq!(ca.root_cert_der().unwrap(), old.der().as_ref());
        assert!(ca.server_config_for_host("example.com").is_ok());
    }

    #[test]
    fn windows_store_readonly_check_works_without_admin() {
        let store = WindowsCertStore;
        // Read-only query for a non-existent thumbprint must succeed without elevation
        let fake_thumbprint = "0".repeat(64);
        let res = store.is_installed(CaStoreScope::LocalMachineRoot, &fake_thumbprint);
        assert!(
            res.is_ok(),
            "Read-only LocalMachine\\ROOT check must succeed without admin: {res:?}"
        );
        assert!(!res.unwrap());
    }

    #[tokio::test]
    async fn leaf_cert_signing_san_and_lru_cache_hit() {
        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        );
        ca.ensure_initialized().await.unwrap();

        let cfg1 = ca.server_config_for_host("ads.example.com").unwrap();
        let cfg2 = ca.server_config_for_host("ADS.EXAMPLE.COM.").unwrap();
        assert!(
            Arc::ptr_eq(&cfg1, &cfg2),
            "Normalized host lookup must hit the moka LRU cache"
        );
        assert_eq!(ca.leaf_cache_len(), 1);

        // IP address SAN support
        let ip_cfg = ca.server_config_for_host("127.0.0.1").unwrap();
        let ip_cfg2 = ca.server_config_for_host("127.0.0.1").unwrap();
        assert!(Arc::ptr_eq(&ip_cfg, &ip_cfg2));
        assert_eq!(ca.leaf_cache_len(), 2);
    }

    #[test]
    fn bypass_policy_matches_defaults_wildcards_and_pinning_fallbacks() {
        let cfg = AppConfig::default();
        let policy = DefaultBypassPolicy::new(effective_bypass_entries(&cfg));

        // Banking
        for host in [
            "login.sparkasse.de",
            "sparkasse.de",
            "banking.ing.de",
            "www.consorsbank.de",
            "app.n26.com",
        ] {
            assert!(
                matches!(policy.decide(host, 443), TlsDecision::Passthrough { .. }),
                "Banking host {host} must be bypassed"
            );
        }

        // Payment
        for host in [
            "www.paypal.com",
            "api.stripe.com",
            "checkout.klarna.com",
            "live.adyen.com",
        ] {
            assert!(
                matches!(policy.decide(host, 443), TlsDecision::Passthrough { .. }),
                "Payment host {host} must be bypassed"
            );
        }

        // Windows Update
        for host in [
            "fe2.update.microsoft.com",
            "ctldl.windowsupdate.com",
            "au.download.windowsupdate.com",
        ] {
            assert!(
                matches!(policy.decide(host, 443), TlsDecision::Passthrough { .. }),
                "Windows Update host {host} must be bypassed"
            );
        }

        // MS / Google Auth
        for host in [
            "login.microsoftonline.com",
            "login.live.com",
            "accounts.google.com",
            "oauth2.googleapis.com",
        ] {
            assert!(
                matches!(policy.decide(host, 443), TlsDecision::Passthrough { .. }),
                "Auth host {host} must be bypassed"
            );
        }

        // Steam / Games / Anti-Cheat
        for host in [
            "store.steampowered.com",
            "cdn.steamcontent.com",
            "launcher.epicgames.com",
            "api.easyanticheat.net",
            "service.battleye.com",
            "auth.riotgames.com",
        ] {
            assert!(
                matches!(policy.decide(host, 443), TlsDecision::Passthrough { .. }),
                "Gaming/Anti-Cheat host {host} must be bypassed"
            );
        }

        // Normal inspectable domains
        assert_eq!(policy.decide("example.com", 443), TlsDecision::Inspect);
        assert_eq!(
            policy.decide("ads.tracker.example", 443),
            TlsDecision::Inspect
        );

        // Custom glob wildcard
        let mut entries = policy.list_entries();
        entries.push(BypassEntry {
            pattern: "api-*.custombank.test".to_string(),
            category: BypassCategory::UserCustom,
            enabled: true,
            builtin: false,
            note: None,
        });
        policy.set_entries(entries);
        assert!(matches!(
            policy.decide("API-EU1.CUSTOMBANK.TEST", 443),
            TlsDecision::Passthrough { .. }
        ));
        assert_eq!(
            policy.decide("www.custombank.test", 443),
            TlsDecision::Inspect
        );

        // Auto-pinning fallback
        policy.record_pinning_failure("Pinned.App.Example.");
        assert_eq!(
            policy.decide("pinned.app.example", 443),
            TlsDecision::Passthrough {
                reason: "auto_pinning_fallback".to_string()
            }
        );
        assert!(policy.list_entries().iter().any(|e| {
            e.pattern == "pinned.app.example" && e.category == BypassCategory::AutoPinningFallback
        }));
    }

    #[tokio::test]
    async fn mitm_roundtrip_allow_and_block_against_local_tls_server() {
        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let (upstream_port, upstream_cert_der, server_task) =
            spawn_local_https_server(Arc::clone(&upstream_hits)).await;

        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());

        // Initialize CA and install in mock store, then reload from disk to prove persisted CA
        // chains properly to minted leaf certs!
        let ca_init = LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            Arc::clone(&store) as Arc<dyn CaStoreBackend>,
        );
        ca_init.install_to_windows_store().await.unwrap();
        let root_ca_der = ca_init.root_cert_der().unwrap();
        drop(ca_init);

        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        assert!(ca.is_ready_for_mitm());

        let bypass = Arc::new(DefaultBypassPolicy::new(Vec::new()));
        let upstream_client_cfg = build_client_config_trusting(&[upstream_cert_der]);
        let handler = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            bypass,
            true,
            upstream_client_cfg,
        ));

        let bridge = Arc::new(MockFilterBridge::new());
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);

        let handler_clone = Arc::clone(&handler);
        let bridge_clone: Arc<dyn DecryptedHttpBridge> = bridge.clone();
        let mitm_task = tokio::spawn(async move {
            let boxed: BoxedStream = Box::pin(server_io);
            run_planned(
                handler_clone.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                boxed,
                bridge_clone,
            )
            .await
        });

        // Client trusts ONLY our local Root CA (not the upstream self-signed server cert!)
        let client_tls_cfg = build_client_config_trusting(&[root_ca_der]);
        let connector = TlsConnector::from(client_tls_cfg);
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .expect("Client TLS handshake with MITM leaf cert must succeed");

        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_task = tokio::spawn(async move {
            let _ = conn.await;
        });

        // 1. Allowed request -> forwarded to upstream HTTPS server
        let req_ok = Request::builder()
            .method("GET")
            .uri("/api/hello")
            .header("host", format!("127.0.0.1:{upstream_port}"))
            .body(Full::new(Bytes::new()))
            .unwrap();
        let resp_ok = sender.send_request(req_ok).await.unwrap();
        assert_eq!(resp_ok.status(), StatusCode::OK);
        assert_eq!(
            resp_ok
                .headers()
                .get("x-upstream-server")
                .and_then(|v| v.to_str().ok()),
            Some("local-test-tls")
        );
        let body_ok = resp_ok.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body_ok.as_ref(), b"upstream-ok:/api/hello");
        assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

        // 2. Blocked request over SAME keep-alive TLS tunnel -> HTTP 403 directly, upstream untouched!
        let req_blocked = Request::builder()
            .method("GET")
            .uri("/ads/banner.js")
            .header("host", format!("127.0.0.1:{upstream_port}"))
            .body(Full::new(Bytes::new()))
            .unwrap();
        let resp_blocked = sender.send_request(req_blocked).await.unwrap();
        assert_eq!(resp_blocked.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            resp_blocked
                .headers()
                .get("x-netshield-blocked")
                .and_then(|v| v.to_str().ok()),
            Some("1")
        );
        let body_blocked = resp_blocked.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body_blocked.as_ref(), b"Blocked by Nopane");
        assert_eq!(
            upstream_hits.load(Ordering::SeqCst),
            1,
            "Blocked HTTPS request must NEVER contact upstream"
        );

        let seen = bridge.seen_urls.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].ends_with("/api/hello"));
        assert!(seen[1].ends_with("/ads/banner.js"));

        drop(sender);
        let _ = conn_task.await;
        let _ = mitm_task.await;
        server_task.abort();
    }

    #[tokio::test]
    async fn mitm_records_pinning_failure_when_client_rejects_leaf_cert() {
        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        ca.install_to_windows_store().await.unwrap();

        let bypass = Arc::new(DefaultBypassPolicy::new(Vec::new()));
        let upstream_cfg = build_client_config_trusting(&[]);
        let handler = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            Arc::clone(&bypass) as Arc<dyn BypassPolicy>,
            true,
            upstream_cfg,
        ));

        let (client_io, server_io) = tokio::io::duplex(32 * 1024);
        let bridge: Arc<dyn DecryptedHttpBridge> = Arc::new(MockFilterBridge::new());

        let mitm_task = tokio::spawn(async move {
            let boxed: BoxedStream = Box::pin(server_io);
            run_planned(
                handler.as_ref(),
                "pinned.service.test".to_string(),
                443,
                boxed,
                bridge,
            )
            .await
        });

        // Client with empty root store rejects our MITM leaf cert (simulates cert pinning -> UnknownCA alert)
        let untrusting_client = TlsConnector::from(build_client_config_trusting(&[]));
        let client_res = untrusting_client
            .connect(
                ServerName::try_from("pinned.service.test".to_string()).unwrap(),
                client_io,
            )
            .await;
        assert!(client_res.is_err(), "Pinning client must reject MITM cert");

        let mitm_res = mitm_task.await.unwrap();
        assert!(
            mitm_res.is_err(),
            "MITM handshake must return error on client alert"
        );

        // Subsequent connections to this host must automatically bypass!
        assert_eq!(
            bypass.decide("pinned.service.test", 443),
            TlsDecision::Passthrough {
                reason: "auto_pinning_fallback".to_string()
            }
        );
    }

    #[tokio::test]
    async fn mitm_falls_back_to_passthrough_when_ca_not_installed() {
        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let (upstream_port, upstream_cert_der, server_task) =
            spawn_local_https_server(Arc::clone(&upstream_hits)).await;

        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        // CA is NOT initialized and NOT installed -> must fall back safely to transparent TCP passthrough!
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        let bypass = Arc::new(DefaultBypassPolicy::new(Vec::new()));
        let handler = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            bypass,
            true,
            build_client_config_trusting(&[]),
        ));

        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let bridge: Arc<dyn DecryptedHttpBridge> = Arc::new(MockFilterBridge::new());
        let mitm_task = tokio::spawn(async move {
            let boxed: BoxedStream = Box::pin(server_io);
            run_planned(
                handler.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                boxed,
                bridge,
            )
            .await
        });

        // Client trusts ONLY the upstream server cert -> handshake succeeds ONLY if passthrough happened!
        let connector = TlsConnector::from(build_client_config_trusting(&[upstream_cert_der]));
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .expect("Transparent passthrough TLS handshake directly with upstream must succeed");

        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_task = tokio::spawn(async move {
            let _ = conn.await;
        });

        let req = Request::builder()
            .method("GET")
            .uri("/direct")
            .header("host", format!("127.0.0.1:{upstream_port}"))
            .body(Full::new(Bytes::new()))
            .unwrap();
        let resp = sender.send_request(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.as_ref(), b"upstream-ok:/direct");
        assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);

        drop(sender);
        let _ = conn_task.await;
        let _ = mitm_task.await;
        server_task.abort();
    }

    #[tokio::test]
    async fn mitm_falls_back_to_passthrough_when_disabled_or_bypassed() {
        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let (upstream_port, upstream_cert_der, server_task) =
            spawn_local_https_server(Arc::clone(&upstream_hits)).await;

        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        ca.install_to_windows_store().await.unwrap();
        assert!(ca.is_ready_for_mitm());

        // Case A: https_inspection_enabled = false -> passthrough even with installed CA
        let handler_disabled = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            Arc::clone(&ca),
            Arc::new(DefaultBypassPolicy::new(Vec::new())),
            false,
            build_client_config_trusting(&[]),
        ));
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let bridge: Arc<dyn DecryptedHttpBridge> = Arc::new(MockFilterBridge::new());
        let task_a = tokio::spawn(async move {
            run_planned(
                handler_disabled.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                Box::pin(server_io),
                bridge,
            )
            .await
        });
        let connector = TlsConnector::from(build_client_config_trusting(std::slice::from_ref(
            &upstream_cert_der,
        )));
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .expect("Passthrough when https_inspection_enabled=false must succeed directly");
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_a = tokio::spawn(async move {
            let _ = conn.await;
        });
        let resp = sender
            .send_request(
                Request::builder()
                    .uri("/disabled-mitm")
                    .header("host", format!("127.0.0.1:{upstream_port}"))
                    .body(Full::new(Bytes::new()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        drop(sender);
        let _ = conn_a.await;
        let _ = task_a.await;

        // Case B: host explicitly bypassed -> passthrough even with https_inspection_enabled=true & installed CA
        let bypass = Arc::new(DefaultBypassPolicy::new(vec![BypassEntry {
            pattern: "127.0.0.1".to_string(),
            category: BypassCategory::UserCustom,
            enabled: true,
            builtin: false,
            note: None,
        }]));
        let handler_bypassed = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            bypass,
            true,
            build_client_config_trusting(&[]),
        ));
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let bridge: Arc<dyn DecryptedHttpBridge> = Arc::new(MockFilterBridge::new());
        let task_b = tokio::spawn(async move {
            run_planned(
                handler_bypassed.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                Box::pin(server_io),
                bridge,
            )
            .await
        });
        let connector = TlsConnector::from(build_client_config_trusting(&[upstream_cert_der]));
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .expect("Passthrough for bypassed host must succeed directly");
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_b = tokio::spawn(async move {
            let _ = conn.await;
        });
        let resp = sender
            .send_request(
                Request::builder()
                    .uri("/bypassed-host")
                    .header("host", format!("127.0.0.1:{upstream_port}"))
                    .body(Full::new(Bytes::new()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(upstream_hits.load(Ordering::SeqCst), 2);
        drop(sender);
        let _ = conn_b.await;
        let _ = task_b.await;
        server_task.abort();
    }

    #[test]
    fn build_tls_stack_factory_succeeds_without_side_effects() {
        let tmp = TempDir::new().unwrap();
        let cfg = AppConfig::default();
        let stack = build_tls_stack(&cfg, tmp.path()).unwrap();
        let status = stack.cert_authority.status();
        assert!(!status.initialized);
        assert!(!status.installed_in_store);
        assert!(status.requires_uac_for_store_ops);
        assert!(!tmp.path().join("ca").exists());
    }

    #[test]
    fn detects_upgrade_requests_case_insensitively() {
        use hyper::header::{HeaderValue, CONNECTION, UPGRADE};

        let mut h = hyper::HeaderMap::new();
        h.insert(CONNECTION, HeaderValue::from_static("keep-alive, Upgrade"));
        h.insert(UPGRADE, HeaderValue::from_static("WebSocket"));
        assert!(crate::mitm::is_upgrade_request(&h));

        let mut missing_conn = hyper::HeaderMap::new();
        missing_conn.insert(UPGRADE, HeaderValue::from_static("websocket"));
        assert!(!crate::mitm::is_upgrade_request(&missing_conn));

        let mut normal = hyper::HeaderMap::new();
        normal.insert(CONNECTION, HeaderValue::from_static("keep-alive"));
        assert!(!crate::mitm::is_upgrade_request(&normal));
    }

    async fn spawn_local_wss_echo_server(
        upstream_hits: Arc<AtomicUsize>,
    ) -> (u16, Vec<u8>, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "127.0.0.1");
        params.subject_alt_names = vec![SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST))];
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().as_ref().to_vec();

        let provider = crate::ring_crypto_provider();
        let mut srv_cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .unwrap();
        srv_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        let acceptor = TlsAcceptor::from(Arc::new(srv_cfg));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let handle = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                let hits = Arc::clone(&upstream_hits);
                tokio::spawn(async move {
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        let service = service_fn(move |mut req: Request<Incoming>| {
                            let hits = Arc::clone(&hits);
                            async move {
                                hits.fetch_add(1, Ordering::SeqCst);
                                assert!(crate::mitm::is_upgrade_request(req.headers()));
                                assert_eq!(
                                    req.headers()
                                        .get("sec-websocket-key")
                                        .and_then(|v| v.to_str().ok()),
                                    Some("dGhlIHNhbXBsZSBub25jZQ==")
                                );
                                assert_eq!(
                                    req.headers()
                                        .get("sec-websocket-protocol")
                                        .and_then(|v| v.to_str().ok()),
                                    Some("chat")
                                );
                                assert_eq!(
                                    req.headers().get("origin").and_then(|v| v.to_str().ok()),
                                    Some("https://discord.example")
                                );

                                let on_upgrade = hyper::upgrade::on(&mut req);
                                tokio::spawn(async move {
                                    if let Ok(upgraded) = on_upgrade.await {
                                        let mut io = TokioIo::new(upgraded);
                                        let mut buf = [0u8; 1024];
                                        while let Ok(n) = io.read(&mut buf).await {
                                            if n == 0 {
                                                break;
                                            }
                                            let mut reply = b"echo:".to_vec();
                                            reply.extend_from_slice(&buf[..n]);
                                            if io.write_all(&reply).await.is_err() {
                                                break;
                                            }
                                            let _ = io.flush().await;
                                        }
                                    }
                                });

                                Ok::<_, Infallible>(
                                    Response::builder()
                                        .status(StatusCode::SWITCHING_PROTOCOLS)
                                        .header("connection", "Upgrade")
                                        .header("upgrade", "websocket")
                                        .header(
                                            "sec-websocket-accept",
                                            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=",
                                        )
                                        .header("sec-websocket-protocol", "chat")
                                        .body(Full::new(Bytes::new()))
                                        .unwrap(),
                                )
                            }
                        });
                        let _ = hyper::server::conn::http1::Builder::new()
                            .serve_connection(TokioIo::new(tls), service)
                            .with_upgrades()
                            .await;
                    }
                });
            }
        });

        (port, cert_der, handle)
    }

    #[tokio::test]
    async fn mitm_websocket_upgrade_switches_protocols_and_echoes_bidirectionally() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let (upstream_port, upstream_cert_der, server_task) =
            spawn_local_wss_echo_server(Arc::clone(&upstream_hits)).await;

        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        ca.install_to_windows_store().await.unwrap();
        let root_ca_der = ca.root_cert_der().unwrap();

        let bypass = Arc::new(DefaultBypassPolicy::new(Vec::new()));
        let handler = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            bypass,
            true,
            build_client_config_trusting(&[upstream_cert_der]),
        ));

        let bridge = Arc::new(MockFilterBridge::new());
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let bridge_clone: Arc<dyn DecryptedHttpBridge> = bridge.clone();
        let mitm_task = tokio::spawn(async move {
            run_planned(
                handler.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                Box::pin(server_io),
                bridge_clone,
            )
            .await
        });

        let connector = TlsConnector::from(build_client_config_trusting(&[root_ca_der]));
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .expect("Client TLS handshake with MITM leaf cert must succeed");

        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_task = tokio::spawn(async move {
            let _ = conn.with_upgrades().await;
        });

        let req = Request::builder()
            .method("GET")
            .uri("/ws/chat?v=10")
            .header("host", format!("127.0.0.1:{upstream_port}"))
            .header("connection", "keep-alive, Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-protocol", "chat")
            .header("origin", "https://discord.example")
            .body(Full::new(Bytes::new()))
            .unwrap();

        let mut resp = sender.send_request(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::SWITCHING_PROTOCOLS);
        assert_eq!(
            resp.headers().get("upgrade").and_then(|v| v.to_str().ok()),
            Some("websocket")
        );
        assert_eq!(
            resp.headers()
                .get("sec-websocket-accept")
                .and_then(|v| v.to_str().ok()),
            Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        );
        assert_eq!(
            resp.headers()
                .get("sec-websocket-protocol")
                .and_then(|v| v.to_str().ok()),
            Some("chat")
        );

        let upgraded = hyper::upgrade::on(&mut resp).await.unwrap();
        let mut ws_io = TokioIo::new(upgraded);

        for msg in [b"hello-twitch".as_slice(), b"second-frame".as_slice()] {
            ws_io.write_all(msg).await.unwrap();
            ws_io.flush().await.unwrap();
            let mut expected = b"echo:".to_vec();
            expected.extend_from_slice(msg);
            let mut buf = vec![0u8; expected.len()];
            ws_io.read_exact(&mut buf).await.unwrap();
            assert_eq!(buf, expected);
        }

        assert_eq!(upstream_hits.load(Ordering::SeqCst), 1);
        let seen = bridge.seen_urls.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].ends_with("/ws/chat?v=10"));

        drop(ws_io);
        drop(sender);
        let _ = conn_task.await;
        let _ = mitm_task.await;
        server_task.abort();
    }

    #[tokio::test]
    async fn mitm_blocks_websocket_upgrade_via_bridge_without_contacting_upstream() {
        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let (upstream_port, upstream_cert_der, server_task) =
            spawn_local_wss_echo_server(Arc::clone(&upstream_hits)).await;

        let tmp = TempDir::new().unwrap();
        let store = Arc::new(InMemoryCertStore::new());
        let ca = Arc::new(LocalCertAuthority::with_store_backend(
            CaStoreScope::LocalMachineRoot,
            tmp.path().to_path_buf(),
            store,
        ));
        ca.install_to_windows_store().await.unwrap();
        let root_ca_der = ca.root_cert_der().unwrap();

        let bypass = Arc::new(DefaultBypassPolicy::new(Vec::new()));
        let handler = Arc::new(MitmConnectHandler::with_upstream_tls_config(
            ca,
            bypass,
            true,
            build_client_config_trusting(&[upstream_cert_der]),
        ));

        let bridge = Arc::new(MockFilterBridge::new());
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let bridge_clone: Arc<dyn DecryptedHttpBridge> = bridge.clone();
        let mitm_task = tokio::spawn(async move {
            run_planned(
                handler.as_ref(),
                "127.0.0.1".to_string(),
                upstream_port,
                Box::pin(server_io),
                bridge_clone,
            )
            .await
        });

        let connector = TlsConnector::from(build_client_config_trusting(&[root_ca_der]));
        let client_tls = connector
            .connect(
                ServerName::try_from("127.0.0.1".to_string()).unwrap(),
                client_io,
            )
            .await
            .unwrap();

        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(client_tls))
            .await
            .unwrap();
        let conn_task = tokio::spawn(async move {
            let _ = conn.with_upgrades().await;
        });

        let req = Request::builder()
            .method("GET")
            .uri("/ads/tracker-ws")
            .header("host", format!("127.0.0.1:{upstream_port}"))
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-version", "13")
            .body(Full::new(Bytes::new()))
            .unwrap();

        let resp = sender.send_request(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            resp.headers()
                .get("x-netshield-blocked")
                .and_then(|v| v.to_str().ok()),
            Some("1")
        );
        assert_eq!(
            upstream_hits.load(Ordering::SeqCst),
            0,
            "Blocked WebSocket upgrade must NEVER contact upstream"
        );

        drop(sender);
        let _ = conn_task.await;
        let _ = mitm_task.await;
        server_task.abort();
    }
}
