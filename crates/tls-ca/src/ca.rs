//! Local ECDSA P-256 Root CA management, Windows DPAPI + NTFS-ACL private key protection,
//! and dynamic leaf certificate generation with `moka` LRU caching.

use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use contracts::{CaStatus, CaStoreScope, CertAuthority, ContractError};
use moka::sync::Cache;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, Ia5String, IsCa, KeyPair, KeyUsagePurpose, SanType,
    PKCS_ECDSA_P256_SHA256,
};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use tracing::{debug, info, warn};
use x509_parser::prelude::FromDer;
use zeroize::Zeroize;

use crate::bypass::DefaultBypassPolicy;
use crate::win_security::{
    dpapi_protect_current_user, dpapi_unprotect_current_user, harden_file_acl_current_user_only,
};
use crate::win_store::{CaStoreBackend, WindowsCertStore};

pub const CA_SUBJECT_CN: &str = "NetShieldWin Local Root CA";
pub const CA_SUBJECT_DISPLAY: &str = "CN=NetShieldWin Local Root CA, O=NetShieldWin";
pub const ROOT_CA_DER_FILE: &str = "root-ca.cer";
pub const ROOT_CA_PEM_FILE: &str = "root-ca.pem";
pub const ROOT_CA_KEY_DPAPI_FILE: &str = "root-ca.key.dpapi";

const LEAF_CACHE_MAX_CAPACITY: u64 = 2048;
const LEAF_CACHE_TTL_SECS: u64 = 12 * 3600;
const STORE_STATUS_CACHE_TTL: Duration = Duration::from_secs(2);

struct LoadedCa {
    /// Original persisted DER bytes of `root-ca.cer` (presented in TLS chains & installed in store).
    root_der: CertificateDer<'static>,
    /// `rcgen` signing certificate whose Subject DN and key match `root_der`.
    signing_cert: Certificate,
    /// Root CA ECDSA P-256 private key (held in memory only after DPAPI decryption).
    key_pair: KeyPair,
    subject: String,
    thumbprint_sha256: String,
    thumbprint_sha1: String,
    not_after: DateTime<Utc>,
}

struct CachedInstallState {
    installed: bool,
    checked_at: Instant,
}

/// Manages the strictly local ECDSA P-256 Root CA and dynamic leaf certificate signing.
pub struct LocalCertAuthority {
    store_scope: CaStoreScope,
    ca_dir: PathBuf,
    store: Arc<dyn CaStoreBackend>,
    init_lock: Mutex<()>,
    state: RwLock<Option<Arc<LoadedCa>>>,
    leaf_cache: Cache<String, Arc<ServerConfig>>,
    install_cache: RwLock<Option<CachedInstallState>>,
}

impl LocalCertAuthority {
    /// Creates a `LocalCertAuthority` backed by the real Windows Certificate Store.
    /// Automatically loads an already-generated Root CA from `<data_dir>/ca/` if present.
    pub fn new(store_scope: CaStoreScope, data_dir: PathBuf) -> Self {
        Self::with_store_backend(store_scope, data_dir, Arc::new(WindowsCertStore))
    }

    /// Creates a `LocalCertAuthority` with an injectable store backend (used by tests to avoid
    /// ever touching the real Windows Certificate Store).
    pub fn with_store_backend(
        store_scope: CaStoreScope,
        data_dir: PathBuf,
        store: Arc<dyn CaStoreBackend>,
    ) -> Self {
        let ca_dir = data_dir.join("ca");
        let leaf_cache = Cache::builder()
            .max_capacity(LEAF_CACHE_MAX_CAPACITY)
            .time_to_live(Duration::from_secs(LEAF_CACHE_TTL_SECS))
            .build();

        let authority = Self {
            store_scope,
            ca_dir,
            store,
            init_lock: Mutex::new(()),
            state: RwLock::new(None),
            leaf_cache,
            install_cache: RwLock::new(None),
        };

        // Best-effort load if CA files already exist on disk from a previous run.
        if authority.cer_path().exists() && authority.key_path().exists() {
            match authority.load_from_disk() {
                Ok(loaded) => {
                    info!(
                        thumbprint = %loaded.thumbprint_sha256,
                        "Vorhandene lokale Root-CA erfolgreich geladen"
                    );
                    *authority.state.write().unwrap() = Some(Arc::new(loaded));
                }
                Err(err) => {
                    warn!(error = %err, "Vorhandene Root-CA konnte beim Start nicht geladen werden");
                }
            }
        }

        authority
    }

    pub fn ca_dir(&self) -> &Path {
        &self.ca_dir
    }

    pub fn cer_path(&self) -> PathBuf {
        self.ca_dir.join(ROOT_CA_DER_FILE)
    }

    pub fn pem_path(&self) -> PathBuf {
        self.ca_dir.join(ROOT_CA_PEM_FILE)
    }

    pub fn key_path(&self) -> PathBuf {
        self.ca_dir.join(ROOT_CA_KEY_DPAPI_FILE)
    }

    /// Returns the raw DER bytes of the initialized Root CA certificate, if initialized.
    pub fn root_cert_der(&self) -> Option<Vec<u8>> {
        self.state
            .read()
            .unwrap()
            .as_ref()
            .map(|ca| ca.root_der.as_ref().to_vec())
    }

    /// Returns the number of cached leaf TLS `ServerConfig`s (for diagnostics & tests).
    pub fn leaf_cache_len(&self) -> u64 {
        self.leaf_cache.run_pending_tasks();
        self.leaf_cache.entry_count()
    }

    /// Fast check for the MITM hot path: returns `true` iff the Root CA is initialized AND
    /// installed in the configured certificate store (cached for 2 seconds, invalidated on
    /// install/uninstall).
    pub fn is_ready_for_mitm(&self) -> bool {
        let ca = match self.state.read().unwrap().clone() {
            Some(ca) => ca,
            None => return false,
        };

        if let Some(cached) = self.install_cache.read().unwrap().as_ref() {
            if cached.checked_at.elapsed() < STORE_STATUS_CACHE_TTL {
                return cached.installed;
            }
        }

        let installed = self
            .store
            .is_installed(self.store_scope, &ca.thumbprint_sha256)
            .unwrap_or(false);
        *self.install_cache.write().unwrap() = Some(CachedInstallState {
            installed,
            checked_at: Instant::now(),
        });
        installed
    }

    fn invalidate_install_cache(&self) {
        *self.install_cache.write().unwrap() = None;
    }

    /// Generates (or retrieves from the `moka` LRU cache) a TLS `ServerConfig` with a
    /// short-lived ECDSA P-256 leaf certificate for `host`, signed by our local Root CA.
    pub fn server_config_for_host(&self, host: &str) -> Result<Arc<ServerConfig>, ContractError> {
        let norm = DefaultBypassPolicy::normalize(host);
        if norm.is_empty() {
            return Err(ContractError::TlsError(
                "Leerer Hostname für Leaf-Zertifikat".to_string(),
            ));
        }

        if let Some(cached) = self.leaf_cache.get(&norm) {
            debug!(host = %norm, "Leaf-Zertifikat aus LRU-Cache geladen");
            return Ok(cached);
        }

        let ca = self.state.read().unwrap().clone().ok_or_else(|| {
            ContractError::TlsError(
                "Lokale Root-CA ist nicht initialisiert — Leaf-Zertifikat kann nicht signiert werden"
                    .to_string(),
            )
        })?;

        let server_config = Arc::new(Self::mint_leaf_server_config(&ca, &norm)?);
        self.leaf_cache.insert(norm.clone(), Arc::clone(&server_config));
        debug!(host = %norm, "Neues Leaf-Zertifikat generiert und gecacht");
        Ok(server_config)
    }

    fn mint_leaf_server_config(ca: &LoadedCa, norm_host: &str) -> Result<ServerConfig, ContractError> {
        let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| ContractError::TlsError(format!("Leaf-Key-Generierung fehlgeschlagen: {e}")))?;

        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params.distinguished_name.push(DnType::CommonName, norm_host);
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

        // Short validity: backdated 1 hour for clock skew, valid for 48 hours.
        let now = OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::hours(1);
        params.not_after = now + time::Duration::hours(48);

        if let Ok(ip) = norm_host.parse::<IpAddr>() {
            params.subject_alt_names = vec![SanType::IpAddress(ip)];
        } else {
            let ia5 = Ia5String::try_from(norm_host.to_string()).map_err(|e| {
                ContractError::TlsError(format!("Ungültiger DNS-Name '{norm_host}' für SAN: {e}"))
            })?;
            params.subject_alt_names = vec![SanType::DnsName(ia5)];
        }

        let leaf_cert = params
            .signed_by(&leaf_key, &ca.signing_cert, &ca.key_pair)
            .map_err(|e| {
                ContractError::TlsError(format!(
                    "Signieren des Leaf-Zertifikats für '{norm_host}' fehlgeschlagen: {e}"
                ))
            })?;

        let cert_chain = vec![leaf_cert.der().clone(), ca.root_der.clone()];
        let leaf_key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));

        let provider = crate::ring_crypto_provider();
        let mut server_config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| ContractError::TlsError(format!("rustls ServerConfig-Protokolle: {e}")))?
            .with_no_client_auth()
            .with_single_cert(cert_chain, leaf_key_der)
            .map_err(|e| ContractError::TlsError(format!("rustls ServerConfig-Zertifikat: {e}")))?;

        // Force HTTP/1.1 ALPN so clients speak HTTP/1.1 over our decrypted bridge.
        server_config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(server_config)
    }

    fn compute_sha256_upper(der: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(der);
        hex::encode_upper(h.finalize())
    }

    fn compute_sha1_upper(der: &[u8]) -> String {
        let mut h = Sha1::new();
        h.update(der);
        hex::encode_upper(h.finalize())
    }

    fn parse_cert_metadata(der: &[u8]) -> Result<(String, DateTime<Utc>), ContractError> {
        let (_, x509) = x509_parser::certificate::X509Certificate::from_der(der).map_err(|e| {
            ContractError::TlsError(format!("X.509-Zertifikat konnte nicht geparst werden: {e}"))
        })?;
        let subject = x509.subject().to_string();
        let ts = x509.validity().not_after.timestamp();
        let not_after = Utc
            .timestamp_opt(ts, 0)
            .single()
            .ok_or_else(|| ContractError::TlsError("Ungültiges not_after-Datum im CA-Zertifikat".to_string()))?;
        Ok((subject, not_after))
    }

    fn load_from_disk(&self) -> Result<LoadedCa, ContractError> {
        let cer_bytes = fs::read(self.cer_path()).map_err(|e| {
            ContractError::TlsError(format!("root-ca.cer konnte nicht gelesen werden: {e}"))
        })?;
        let encrypted_key = fs::read(self.key_path()).map_err(|e| {
            ContractError::TlsError(format!("root-ca.key.dpapi konnte nicht gelesen werden: {e}"))
        })?;

        let mut decrypted_key_bytes = dpapi_unprotect_current_user(&encrypted_key)?;
        let mut key_pem = String::from_utf8(decrypted_key_bytes.clone()).map_err(|e| {
            decrypted_key_bytes.zeroize();
            ContractError::TlsError(format!("Entschlüsselter CA-Key ist kein gültiges UTF-8 PEM: {e}"))
        })?;
        decrypted_key_bytes.zeroize();

        let key_pair = KeyPair::from_pem(&key_pem).map_err(|e| {
            key_pem.zeroize();
            ContractError::TlsError(format!("CA-KeyPair konnte nicht aus PEM geladen werden: {e}"))
        })?;
        key_pem.zeroize();

        let (subject, not_after) = Self::parse_cert_metadata(&cer_bytes)?;
        let thumbprint_sha256 = Self::compute_sha256_upper(&cer_bytes);
        let thumbprint_sha1 = Self::compute_sha1_upper(&cer_bytes);

        // Reconstruct `rcgen::Certificate` with the exact same Subject DN & CA constraints from
        // the persisted DER certificate so all leaf certs signed with it match the original Root CA
        // Subject DN, SKI/AKI, and ECDSA P-256 public key.
        let ca_params = CertificateParams::from_ca_cert_der(&CertificateDer::from(cer_bytes.as_slice()))
            .map_err(|e| {
                ContractError::TlsError(format!(
                    "CertificateParams::from_ca_cert_der fehlgeschlagen: {e}"
                ))
            })?;
        let signing_cert = ca_params.self_signed(&key_pair).map_err(|e| {
            ContractError::TlsError(format!("CA-Signing-Kontext konnte nicht erstellt werden: {e}"))
        })?;

        Ok(LoadedCa {
            root_der: CertificateDer::from(cer_bytes),
            signing_cert,
            key_pair,
            subject,
            thumbprint_sha256,
            thumbprint_sha1,
            not_after,
        })
    }

    fn generate_and_persist(&self) -> Result<LoadedCa, ContractError> {
        fs::create_dir_all(&self.ca_dir).map_err(|e| {
            ContractError::TlsError(format!(
                "CA-Verzeichnis '{}' konnte nicht erstellt werden: {e}",
                self.ca_dir.display()
            ))
        })?;

        let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|e| {
            ContractError::TlsError(format!("ECDSA P-256 Root-CA-Key-Generierung fehlgeschlagen: {e}"))
        })?;

        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params.distinguished_name.push(DnType::CommonName, CA_SUBJECT_CN);
        params.distinguished_name.push(DnType::OrganizationName, "NetShieldWin");
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
            KeyUsagePurpose::DigitalSignature,
        ];

        let now = OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::hours(1);
        params.not_after = now + time::Duration::days(3650);

        let ca_cert = params.self_signed(&key_pair).map_err(|e| {
            ContractError::TlsError(format!("Root-CA Selbstsignatur fehlgeschlagen: {e}"))
        })?;

        let der_bytes = ca_cert.der().as_ref().to_vec();
        let pem_string = ca_cert.pem();

        // Encrypt private key with Windows DPAPI (CurrentUser scope ONLY).
        let mut key_pem = key_pair.serialize_pem();
        let encrypted_key =
            dpapi_protect_current_user(key_pem.as_bytes(), "NetShieldWin Local Root CA Private Key")?;
        key_pem.zeroize();

        // Persist public cert (DER + PEM) and DPAPI-encrypted private key.
        let cer_path = self.cer_path();
        let pem_path = self.pem_path();
        let key_path = self.key_path();

        fs::write(&cer_path, &der_bytes).map_err(|e| {
            ContractError::TlsError(format!("Schreiben von '{}' fehlgeschlagen: {e}", cer_path.display()))
        })?;
        fs::write(&pem_path, pem_string.as_bytes()).map_err(|e| {
            ContractError::TlsError(format!("Schreiben von '{}' fehlgeschlagen: {e}", pem_path.display()))
        })?;
        fs::write(&key_path, &encrypted_key).map_err(|e| {
            ContractError::TlsError(format!("Schreiben von '{}' fehlgeschlagen: {e}", key_path.display()))
        })?;

        // Harden private key file NTFS ACL: inheritance disabled, current user SID ONLY.
        harden_file_acl_current_user_only(&key_path)?;

        let (subject, not_after) = Self::parse_cert_metadata(&der_bytes)?;
        let thumbprint_sha256 = Self::compute_sha256_upper(&der_bytes);
        let thumbprint_sha1 = Self::compute_sha1_upper(&der_bytes);

        info!(
            %thumbprint_sha256,
            cer_path = %cer_path.display(),
            "Neue lokale ECDSA P-256 Root-CA erzeugt (DPAPI CurrentUser + gehärtete NTFS-ACL)"
        );

        Ok(LoadedCa {
            root_der: CertificateDer::from(der_bytes),
            signing_cert: ca_cert,
            key_pair,
            subject,
            thumbprint_sha256,
            thumbprint_sha1,
            not_after,
        })
    }

    fn ensure_initialized_sync(&self) -> Result<Arc<LoadedCa>, ContractError> {
        let _guard = self.init_lock.lock().unwrap();

        if let Some(existing) = self.state.read().unwrap().clone() {
            if self.cer_path().exists() && self.key_path().exists() {
                return Ok(existing);
            }
        }

        let loaded = if self.cer_path().exists() && self.key_path().exists() {
            self.load_from_disk()?
        } else {
            self.generate_and_persist()?
        };

        let arc = Arc::new(loaded);
        *self.state.write().unwrap() = Some(Arc::clone(&arc));
        self.leaf_cache.invalidate_all();
        self.invalidate_install_cache();
        Ok(arc)
    }

    fn build_status(&self) -> CaStatus {
        let loaded = self.state.read().unwrap().clone();
        match loaded {
            Some(ca) => {
                let installed = self
                    .store
                    .is_installed(self.store_scope, &ca.thumbprint_sha256)
                    .unwrap_or(false);
                *self.install_cache.write().unwrap() = Some(CachedInstallState {
                    installed,
                    checked_at: Instant::now(),
                });
                CaStatus {
                    initialized: true,
                    installed_in_store: installed,
                    store_scope: self.store_scope,
                    subject: ca.subject.clone(),
                    thumbprint_sha256: Some(ca.thumbprint_sha256.clone()),
                    cert_path: Some(self.cer_path()),
                    not_after: Some(ca.not_after),
                    requires_uac_for_store_ops: self.store_scope.requires_uac(),
                }
            }
            None => CaStatus {
                initialized: false,
                installed_in_store: false,
                store_scope: self.store_scope,
                subject: CA_SUBJECT_DISPLAY.to_string(),
                thumbprint_sha256: None,
                cert_path: Some(self.cer_path()),
                not_after: None,
                requires_uac_for_store_ops: self.store_scope.requires_uac(),
            },
        }
    }
}

#[async_trait]
impl CertAuthority for LocalCertAuthority {
    fn status(&self) -> CaStatus {
        self.build_status()
    }

    async fn ensure_initialized(&self) -> Result<CaStatus, ContractError> {
        let _ = self.ensure_initialized_sync()?;
        Ok(self.build_status())
    }

    async fn install_to_windows_store(&self) -> Result<CaStatus, ContractError> {
        let ca = self.ensure_initialized_sync()?;
        let store = Arc::clone(&self.store);
        let scope = self.store_scope;
        let cert_der = ca.root_der.as_ref().to_vec();
        let cert_path = self.cer_path();
        let sha256 = ca.thumbprint_sha256.clone();

        tokio::task::spawn_blocking(move || store.install(scope, &cert_der, &cert_path, &sha256))
            .await
            .map_err(|e| ContractError::TlsError(format!("CA-Install-Task fehlgeschlagen: {e}")))??;

        self.invalidate_install_cache();
        Ok(self.build_status())
    }

    async fn uninstall_from_windows_store(&self) -> Result<CaStatus, ContractError> {
        // Attempt to load from disk if not loaded yet (so uninstall works after restart even if
        // init wasn't explicitly invoked).
        let ca_opt = {
            let current = self.state.read().unwrap().clone();
            if current.is_some() {
                current
            } else if self.cer_path().exists() && self.key_path().exists() {
                self.ensure_initialized_sync().ok()
            } else {
                None
            }
        };

        let Some(ca) = ca_opt else {
            return Ok(self.build_status());
        };

        let store = Arc::clone(&self.store);
        let scope = self.store_scope;
        let sha256 = ca.thumbprint_sha256.clone();
        let sha1 = ca.thumbprint_sha1.clone();

        tokio::task::spawn_blocking(move || store.uninstall(scope, &sha256, &sha1))
            .await
            .map_err(|e| ContractError::TlsError(format!("CA-Uninstall-Task fehlgeschlagen: {e}")))??;

        self.invalidate_install_cache();
        Ok(self.build_status())
    }
}
