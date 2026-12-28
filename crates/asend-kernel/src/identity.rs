use std::fmt;

pub const PAIR_ALPN: &[u8] = b"asend-pair/1";
pub const BUSINESS_ALPN: &[u8] = b"asend/1";
pub const DATA_ALPN: &[u8] = b"asend-data/1";
pub const HOSTING_OPS_ALPN: &[u8] = b"asend-hosting/1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    Certificate(String),
    Expired,
    InvalidProfile(&'static str),
    UnknownCriticalExtension(String),
    FingerprintMismatch,
    Revoked,
    TlsConfig(String),
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Certificate(e) => write!(f, "certificate error: {e}"),
            Self::Expired => f.write_str("certificate not valid at current time"),
            Self::InvalidProfile(r) => write!(f, "certificate profile violation: {r}"),
            Self::UnknownCriticalExtension(oid) => {
                write!(f, "unknown critical extension {oid}")
            }
            Self::FingerprintMismatch => f.write_str("peer SPKI fingerprint mismatch"),
            Self::Revoked => f.write_str("peer certificate revoked locally"),
            Self::TlsConfig(e) => write!(f, "tls config error: {e}"),
        }
    }
}

impl std::error::Error for IdentityError {}

#[derive(Debug, Clone)]
pub struct EndpointIdentity {
    cert_der: Vec<u8>,
    key_pkcs8: Vec<u8>,
    endpoint_id: [u8; 32],
}

impl EndpointIdentity {
    pub fn cert_der(&self) -> &[u8] {
        &self.cert_der
    }

    pub fn key_pkcs8(&self) -> &[u8] {
        &self.key_pkcs8
    }

    pub fn endpoint_id(&self) -> [u8; 32] {
        self.endpoint_id
    }

    pub fn from_parts(cert_der: Vec<u8>, key_pkcs8: Vec<u8>, endpoint_id: [u8; 32]) -> Self {
        Self {
            cert_der,
            key_pkcs8,
            endpoint_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedCertificate {
    pub endpoint_id: [u8; 32],
}
