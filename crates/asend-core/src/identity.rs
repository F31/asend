use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_kernel::config::{IDENTITY_CERT_FILE, IDENTITY_KEY_FILE};
use asend_kernel::{EndpointIdentity, IdentityError, ValidatedCertificate};

use rcgen::{
    CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
    SerialNumber, PKCS_ED25519,
};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::SignatureScheme;
use rustls::{ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig};
use sha2::{Digest, Sha256};
use x509_parser::certificate::X509Certificate;
use x509_parser::prelude::FromDer;

const ED25519_OID: &str = "1.3.101.112";
const KEY_USAGE_OID: &str = "2.5.29.15";
const BASIC_CONSTRAINTS_OID: &str = "2.5.29.19";

pub fn save_identity_to_dir(identity: &EndpointIdentity, dir: &Path) -> Result<(), IdentityError> {
    std::fs::create_dir_all(dir).map_err(|e| IdentityError::Certificate(e.to_string()))?;
    crate::persist::atomic_write(dir, IDENTITY_CERT_FILE, identity.cert_der(), None)
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    crate::persist::atomic_write(dir, IDENTITY_KEY_FILE, identity.key_pkcs8(), Some(0o600))
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    Ok(())
}

pub fn load_identity_from_dir(dir: &Path) -> Result<EndpointIdentity, IdentityError> {
    let cert_der = std::fs::read(dir.join(IDENTITY_CERT_FILE))
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let key_pkcs8 = std::fs::read(dir.join(IDENTITY_KEY_FILE))
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let endpoint_id = spki_sha256(&cert_der)?;
    Ok(EndpointIdentity::from_parts(
        cert_der,
        key_pkcs8,
        endpoint_id,
    ))
}

pub fn spki_sha256(cert_der: &[u8]) -> Result<[u8; 32], IdentityError> {
    let (_, cert) = X509Certificate::from_der(cert_der)
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let mut hasher = Sha256::new();
    hasher.update(cert.public_key().raw);
    Ok(hasher.finalize().into())
}

pub fn load_or_generate_in_dir(dir: &Path) -> Result<EndpointIdentity, IdentityError> {
    let cert = dir.join(IDENTITY_CERT_FILE);
    let key = dir.join(IDENTITY_KEY_FILE);
    match (cert.exists(), key.exists()) {
        (true, true) => load_identity_from_dir(dir),
        (false, false) => {
            let identity = generate_identity()?;
            save_identity_to_dir(&identity, dir)?;
            load_identity_from_dir(dir)
        }
        _ => Err(IdentityError::Certificate(
            "incomplete identity directory".to_string(),
        )),
    }
}

pub fn generate_identity() -> Result<EndpointIdentity, IdentityError> {
    let mut serial_bytes = [0u8; 8];
    getrandom::fill(&mut serial_bytes).map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let serial = u64::from_be_bytes(serial_bytes) & 0x7fff_ffff_ffff_ffff;
    generate_identity_at(SystemTime::now(), if serial == 0 { 1 } else { serial })
}

pub fn generate_identity_at(
    now: SystemTime,
    serial: u64,
) -> Result<EndpointIdentity, IdentityError> {
    let key = KeyPair::generate_for(&PKCS_ED25519)
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let mut params = CertificateParams::new(Vec::new())
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    params.distinguished_name.push(DnType::CommonName, "asend");
    let serial = if serial == 0 { 1 } else { serial };
    params.serial_number = Some(SerialNumber::from(serial));
    let now_time = ::time::OffsetDateTime::from(now);
    params.not_before = now_time - ::time::Duration::hours(1);
    params.not_after = now_time + ::time::Duration::days(364);
    params.is_ca = IsCa::ExplicitNoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ClientAuth,
        ExtendedKeyUsagePurpose::ServerAuth,
    ];
    let cert = params
        .self_signed(&key)
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;
    let cert_der = cert.der().to_vec();
    let endpoint_id = spki_sha256(&cert_der)?;
    let key_pkcs8 = key.serialize_der();
    Ok(EndpointIdentity::from_parts(
        cert_der,
        key_pkcs8,
        endpoint_id,
    ))
}

pub fn validate_certificate(
    cert_der: &[u8],
    now: SystemTime,
    expected_pin: Option<[u8; 32]>,
    revoked: &[[u8; 32]],
) -> Result<ValidatedCertificate, IdentityError> {
    let (_, cert) = X509Certificate::from_der(cert_der)
        .map_err(|e| IdentityError::Certificate(e.to_string()))?;

    if cert.version().0 != 2 {
        return Err(IdentityError::InvalidProfile("not X.509 v3"));
    }
    if cert.subject().to_string() != cert.issuer().to_string() {
        return Err(IdentityError::InvalidProfile("not self-issued"));
    }
    if cert.subject().to_string() != "CN=asend" {
        return Err(IdentityError::InvalidProfile("subject CN must be asend"));
    }
    let serial = cert.raw_serial();
    if serial.is_empty() || serial.iter().all(|b| *b == 0) || serial[0] & 0x80 != 0 {
        return Err(IdentityError::InvalidProfile(
            "serial must be nonzero positive",
        ));
    }
    let spki = cert.public_key();
    if spki.algorithm.algorithm.to_id_string() != ED25519_OID || spki.algorithm.parameters.is_some()
    {
        return Err(IdentityError::InvalidProfile(
            "SPKI must be Ed25519 with absent parameters",
        ));
    }

    let bc = cert
        .basic_constraints()
        .map_err(|e| IdentityError::Certificate(e.to_string()))?
        .ok_or(IdentityError::InvalidProfile("BasicConstraints missing"))?;
    if bc.value.ca {
        return Err(IdentityError::InvalidProfile(
            "BasicConstraints CA must be false",
        ));
    }

    let ku = cert
        .key_usage()
        .map_err(|e| IdentityError::Certificate(e.to_string()))?
        .ok_or(IdentityError::InvalidProfile("KeyUsage missing"))?;
    if ku.value.flags != 1 {
        return Err(IdentityError::InvalidProfile(
            "KeyUsage must be digitalSignature only",
        ));
    }

    let eku = cert
        .extended_key_usage()
        .map_err(|e| IdentityError::Certificate(e.to_string()))?
        .ok_or(IdentityError::InvalidProfile("ExtendedKeyUsage missing"))?;
    if !eku.value.client_auth || !eku.value.server_auth {
        return Err(IdentityError::InvalidProfile(
            "ExtendedKeyUsage must include clientAuth and serverAuth",
        ));
    }

    for ext in cert.extensions() {
        if ext.critical {
            let oid = ext.oid.to_id_string();
            if oid != KEY_USAGE_OID && oid != BASIC_CONSTRAINTS_OID {
                return Err(IdentityError::UnknownCriticalExtension(oid));
            }
        }
    }

    let now_secs = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| IdentityError::Expired)?
        .as_secs() as i64;
    let validity = cert.validity();
    if now_secs < validity.not_before.timestamp() || now_secs > validity.not_after.timestamp() {
        return Err(IdentityError::Expired);
    }
    if validity.not_after.timestamp() - validity.not_before.timestamp() > 365 * 86_400 {
        return Err(IdentityError::InvalidProfile("validity exceeds 365 days"));
    }

    cert.verify_signature(None)
        .map_err(|e| IdentityError::Certificate(format!("self-signature: {e}")))?;

    let endpoint_id = spki_sha256(cert_der)?;
    if let Some(expected) = expected_pin {
        if endpoint_id != expected {
            return Err(IdentityError::FingerprintMismatch);
        }
    }
    if revoked.contains(&endpoint_id) {
        return Err(IdentityError::Revoked);
    }
    Ok(ValidatedCertificate { endpoint_id })
}

#[derive(Debug)]
struct PinnedVerifier {
    expected_pin: Option<[u8; 32]>,
    revoked: Vec<[u8; 32]>,
}

impl PinnedVerifier {
    fn check(&self, cert: &CertificateDer<'_>, now: UnixTime) -> Result<(), Error> {
        let now = UNIX_EPOCH + Duration::from_secs(now.as_secs());
        validate_certificate(cert.as_ref(), now, self.expected_pin, &self.revoked)
            .map(|_| ())
            .map_err(|err| Error::General(err.to_string()))
    }

    fn schemes() -> Vec<SignatureScheme> {
        #[allow(deprecated)]
        let alg = rustls::crypto::ring::default_provider().signature_verification_algorithms;
        alg.supported_schemes()
    }

    fn verify_tls13(
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        #[allow(deprecated)]
        let alg = rustls::crypto::ring::default_provider().signature_verification_algorithms;
        rustls::crypto::verify_tls13_signature(message, cert, dss, &alg)
    }
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.check(end_entity, now)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.2 is disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Self::verify_tls13(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        Self::schemes()
    }
}

impl ClientCertVerifier for PinnedVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.check(end_entity, now)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.2 is disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Self::verify_tls13(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        Self::schemes()
    }
}

#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn cert_chain(identity: &EndpointIdentity) -> Vec<CertificateDer<'static>> {
    vec![CertificateDer::from(identity.cert_der().to_vec())]
}

fn private_key(identity: &EndpointIdentity) -> PrivateKeyDer<'static> {
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_pkcs8().to_vec()))
}

pub fn pairing_client_config(
    identity: &EndpointIdentity,
    expected_peer_pin: Option<[u8; 32]>,
    revoked: &[[u8; 32]],
    alpn: &[u8],
) -> Result<Arc<ClientConfig>, IdentityError> {
    let verifier = Arc::new(PinnedVerifier {
        expected_pin: expected_peer_pin,
        revoked: revoked.to_vec(),
    });
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| IdentityError::TlsConfig(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(cert_chain(identity), private_key(identity))
        .map_err(|e| IdentityError::TlsConfig(e.to_string()))?;
    config.alpn_protocols = vec![alpn.to_vec()];
    config.resumption = rustls::client::Resumption::disabled();
    config.enable_early_data = false;
    Ok(Arc::new(config))
}

pub fn pairing_server_config(
    identity: &EndpointIdentity,
    expected_peer_pin: Option<[u8; 32]>,
    revoked: &[[u8; 32]],
    alpn: &[u8],
) -> Result<Arc<ServerConfig>, IdentityError> {
    let verifier = Arc::new(PinnedVerifier {
        expected_pin: expected_peer_pin,
        revoked: revoked.to_vec(),
    });
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| IdentityError::TlsConfig(e.to_string()))?
        .with_client_cert_verifier(verifier)
        .with_single_cert(cert_chain(identity), private_key(identity))
        .map_err(|e| IdentityError::TlsConfig(e.to_string()))?;
    config.alpn_protocols = vec![alpn.to_vec()];
    config.send_tls13_tickets = 0;
    config.max_early_data_size = 0;
    config.send_half_rtt_data = false;
    Ok(Arc::new(config))
}
