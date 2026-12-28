use std::fmt;
use std::time::Duration;

use crate::domain::Subject;

pub const MESSAGES_SCHEMA_VERSION: u32 = 1;
pub const FILES_SCHEMA_VERSION: u32 = 1;
pub const HOSTING_SCHEMA_VERSION: u32 = 2;

pub const MESSAGES_DB_FILE: &str = "messages.db";
pub const FILES_DB_FILE: &str = "files.sqlite";
pub const HOSTING_DB_FILE: &str = "hosting.sqlite";
pub const HOSTING_NODE_FRESH_MS: u64 = 60_000;
pub const HOSTING_MAX_OBJECT_BYTES: u64 = 67_108_864;
pub const HOSTING_BANDWIDTH_WINDOW_MS: u64 = 1_000;
pub const HOSTING_CONTENT_DIR: &str = "hosting-objects";
pub const HOSTING_REMOTE_CONTROL_STATE: &str = "NOT_FROZEN";
pub const FILES_ROOT_DIR: &str = "files";
pub const BINDINGS_FILE: &str = "bindings.json";
pub const DATA_DIR_LOCK_FILE: &str = ".asend-data.lock";
pub const BINDINGS_FORMAT_VERSION: u32 = 1;
pub const IDENTITY_CERT_FILE: &str = "cert.der";
pub const IDENTITY_KEY_FILE: &str = "key.pk8";

pub const MAX_MESSAGE_CONTENT_BYTES: usize = 32_768;
pub const MAX_MESSAGE_TTL_SECONDS: u32 = 604_800;
pub const MAX_CLOCK_SKEW_MS: u64 = 300_000;

pub const MAX_MANIFEST_ENTRIES: usize = 120_000;
pub const MAX_FILE_TOTAL_BYTES: u64 = 1_099_511_627_776;
pub const MAX_FILE_BLOCK_BYTES: u32 = 4_194_304;
pub const DEFAULT_FILE_BLOCK_BYTES: u32 = 65_536;
pub const MAX_MANIFEST_PATH_BYTES: usize = 4096;
pub const MANIFEST_PAGE_ENTRIES: usize = 50;

pub const MAX_CONNECTIONS: usize = 64;
pub const MAX_DISK_JOBS: usize = 8;

pub const MIN_CONTROL_FRAME_BYTES: u32 = 4_096;
pub const MAX_CONTROL_FRAME_BYTES: u32 = 65_536;
pub const DEFAULT_MAX_CONTROL: u32 = MAX_CONTROL_FRAME_BYTES;
pub const DEFAULT_MESSAGE_TTL_SECONDS: u32 = 60;
pub const DEFAULT_RUNTIME_MAX_CONCURRENCY: usize = 100_000;

pub const DEFAULT_RUNTIME_CONCURRENCY: usize = 8;
pub const DEFAULT_RUNTIME_SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
pub const DEFAULT_RUNTIME_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

pub const DEFAULT_MANIFEST_PAGE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_PROGRESS_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_CHECK_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_COMMITTING_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_CONFIRM_TIMEOUT: Duration = Duration::from_secs(300);

pub const DEFAULT_HANDSHAKE_STEP_TIMEOUT: Duration = Duration::from_secs(10);
pub const HOSTING_REMOTE_MAX_CONNECTIONS: usize = 16;
pub const DEFAULT_BUSINESS_READ_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT: Duration = Duration::from_secs(10);
pub const DEFAULT_DATA_TIMEOUT: Duration = Duration::from_secs(30);
pub const BUSINESS_READ_CHUNK: usize = 8192;
pub const DATA_READ_CHUNK: usize = 8192;
pub const DEFAULT_DATA_HANDSHAKE_LIMIT: usize = 8;

pub const DEFAULT_PAIRING_WINDOW: Duration = Duration::from_secs(120);
pub const DEFAULT_FILE_RECEIVE_WAIT: Duration = Duration::from_secs(120);
pub const DEFAULT_PAIRING_CONFIRM_TTL: Duration = Duration::from_secs(300);
pub const DEFAULT_TRUST_TTL: Duration = Duration::from_secs(3600);
pub const DEFAULT_RELAY_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_RELAY_CONFIRM_WINDOW_MS: u64 = 300_000;
pub const DEFAULT_DISCOVERY_BROWSE_TIMEOUT: Duration = Duration::from_secs(2);
pub const DEFAULT_DISCOVERY_IDLE_WAIT: Duration = Duration::from_secs(3600);
pub const DEFAULT_PAIRING_HANDSHAKE_STEP: Duration = Duration::from_secs(5);
pub const DEFAULT_RUNTIME_ERROR_BACKOFF: Duration = Duration::from_millis(50);
pub const DEFAULT_RELAY_RETRY_DELAY: Duration = Duration::from_millis(250);
pub const DEFAULT_MESSAGE_SEND_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_GROUP_SEND_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_MESSAGE_RETRY_DELAY: Duration = Duration::from_millis(250);
pub const DEFAULT_SEND_RETRY_DELAY: Duration = Duration::from_millis(100);
pub const DEFAULT_CONNECTION_SHUTDOWN_GRACE: Duration = Duration::from_secs(1);
pub const DEFAULT_DISCOVERY_DRAIN_TIMEOUT: Duration = Duration::from_secs(1);
pub const DEFAULT_CONNECTION_READ_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_STORAGE_BUSY_TIMEOUT: Duration = Duration::from_secs(1);
pub const DEFAULT_STORAGE_QUEUE_CAPACITY: usize = 64;
/// Stack size for async entrypoint threads; matches common Unix main-thread
/// default and prevents Windows' smaller default stack from overflowing on
/// large file-transfer futures.
pub const RUNTIME_THREAD_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Typed runtime limits validated at startup and from explicit sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeConfig {
    pub concurrency: usize,
    pub sample_interval: Duration,
    pub shutdown_timeout: Duration,
    pub extensions_enabled: bool,
    pub auto_public: bool,
    pub contribute_uploads: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            concurrency: DEFAULT_RUNTIME_CONCURRENCY,
            sample_interval: DEFAULT_RUNTIME_SAMPLE_INTERVAL,
            shutdown_timeout: DEFAULT_RUNTIME_SHUTDOWN_TIMEOUT,
            extensions_enabled: false,
            auto_public: false,
            contribute_uploads: false,
        }
    }
}

impl RuntimeConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.concurrency == 0 || self.concurrency > DEFAULT_RUNTIME_MAX_CONCURRENCY {
            return Err(ConfigError::InvalidValue {
                key: "concurrency",
                reason: "must be in 1..=100000",
            });
        }
        if self.sample_interval.is_zero() {
            return Err(ConfigError::InvalidValue {
                key: "sample_interval_ms",
                reason: "must be greater than zero",
            });
        }
        if self.shutdown_timeout.is_zero() {
            return Err(ConfigError::InvalidValue {
                key: "shutdown_timeout_ms",
                reason: "must be greater than zero",
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSource {
    Default,
    Cli,
    Environment,
    File,
}

impl ConfigSource {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Cli => "cli",
            Self::Environment => "environment",
            Self::File => "file",
        }
    }

    pub const fn is_supported(self) -> bool {
        matches!(self, Self::Default | Self::Cli)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    UnsupportedSource(ConfigSource),
    DuplicateKey(&'static str),
    InvalidValue {
        key: &'static str,
        reason: &'static str,
    },
    UnknownKey(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSource(source) => {
                write!(f, "unsupported configuration source {}", source.name())
            }
            Self::DuplicateKey(key) => write!(f, "duplicate configuration key {key}"),
            Self::InvalidValue { key, reason } => {
                write!(f, "invalid configuration value for {key}: {reason}")
            }
            Self::UnknownKey(key) => write!(f, "unknown configuration key {key}"),
        }
    }
}

impl std::error::Error for ConfigError {}

pub const HOSTING_PLATFORM_LOCATION_MAX_LEN: usize = 128;

/// Explicit platform hosting opt-in. Platform mode is disabled by default and
/// can only be configured from typed defaults/CLI values; environment and file
/// sources are rejected. When enabled it binds one configured tenant to one
/// independent platform service subject and records a public data location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformConfig {
    enabled: bool,
    tenant_id: Option<[u8; 16]>,
    service_subject: Option<Subject>,
    data_location: Option<String>,
}

impl Default for HostingPlatformConfig {
    fn default() -> Self {
        Self::disabled()
    }
}

impl HostingPlatformConfig {
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            tenant_id: None,
            service_subject: None,
            data_location: None,
        }
    }

    pub fn explicit(
        tenant_id: [u8; 16],
        service_subject: Subject,
        data_location: impl Into<String>,
    ) -> Result<Self, ConfigError> {
        let config = Self {
            enabled: true,
            tenant_id: Some(tenant_id),
            service_subject: Some(service_subject),
            data_location: Some(data_location.into()),
        };
        config.validate()?;
        Ok(config)
    }

    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub const fn tenant_id(&self) -> Option<[u8; 16]> {
        self.tenant_id
    }

    pub const fn service_subject(&self) -> Option<Subject> {
        self.service_subject
    }

    pub fn data_location(&self) -> Option<&str> {
        self.data_location.as_deref()
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if !self.enabled {
            if self.tenant_id.is_some()
                || self.service_subject.is_some()
                || self.data_location.is_some()
            {
                return Err(ConfigError::InvalidValue {
                    key: "hosting_platform",
                    reason: "disabled platform mode cannot carry platform settings",
                });
            }
            return Ok(());
        }
        let Some(tenant_id) = self.tenant_id else {
            return Err(ConfigError::InvalidValue {
                key: "platform_tenant",
                reason: "required when platform mode is enabled",
            });
        };
        if tenant_id.iter().all(|byte| *byte == 0) {
            return Err(ConfigError::InvalidValue {
                key: "platform_tenant",
                reason: "must be a non-zero 16-byte hex identifier",
            });
        }
        let Some(service_subject) = self.service_subject else {
            return Err(ConfigError::InvalidValue {
                key: "platform_service_subject",
                reason: "required when platform mode is enabled",
            });
        };
        if !service_subject.valid() {
            return Err(ConfigError::InvalidValue {
                key: "platform_service_subject",
                reason: "domain and peer must be non-zero 16-byte hex identifiers",
            });
        }
        let Some(location) = self.data_location.as_deref() else {
            return Err(ConfigError::InvalidValue {
                key: "platform_data_location",
                reason: "required when platform mode is enabled",
            });
        };
        if location.is_empty()
            || location.len() > HOSTING_PLATFORM_LOCATION_MAX_LEN
            || !location.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')
            })
        {
            return Err(ConfigError::InvalidValue {
                key: "platform_data_location",
                reason: "must be a 1..=128 character public identifier",
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostingPlatformKey {
    Enabled,
    TenantId,
    ServiceDomain,
    ServicePeer,
    DataLocation,
}

impl HostingPlatformKey {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Enabled => "platform_enable",
            Self::TenantId => "platform_tenant",
            Self::ServiceDomain => "platform_service_domain",
            Self::ServicePeer => "platform_service_peer",
            Self::DataLocation => "platform_data_location",
        }
    }

    pub const fn cli_flag(self) -> &'static str {
        match self {
            Self::Enabled => "--platform-enable",
            Self::TenantId => "--platform-tenant",
            Self::ServiceDomain => "--platform-service-domain",
            Self::ServicePeer => "--platform-service-peer",
            Self::DataLocation => "--platform-data-location",
        }
    }

    pub fn from_cli_flag(flag: &str) -> Option<Self> {
        match flag {
            "--platform-enable" => Some(Self::Enabled),
            "--platform-tenant" => Some(Self::TenantId),
            "--platform-service-domain" => Some(Self::ServiceDomain),
            "--platform-service-peer" => Some(Self::ServicePeer),
            "--platform-data-location" => Some(Self::DataLocation),
            _ => None,
        }
    }
}

/// Typed platform configuration overrides. Only explicit CLI values are
/// accepted; environment/file sources fail closed and duplicate keys reject.
#[derive(Debug, Clone, Default)]
pub struct HostingPlatformOverrides {
    entries: Vec<(HostingPlatformKey, String)>,
}

impl HostingPlatformOverrides {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(
        &mut self,
        key: HostingPlatformKey,
        raw: &str,
        source: ConfigSource,
    ) -> Result<(), ConfigError> {
        if !source.is_supported() {
            return Err(ConfigError::UnsupportedSource(source));
        }
        if self.entries.iter().any(|(existing, _)| *existing == key) {
            return Err(ConfigError::DuplicateKey(key.name()));
        }
        if raw.is_empty() {
            return Err(ConfigError::InvalidValue {
                key: key.name(),
                reason: "empty value",
            });
        }
        self.entries.push((key, raw.to_string()));
        Ok(())
    }

    pub fn apply_cli_flag(&mut self, flag: &str, raw: &str) -> Result<(), ConfigError> {
        let key = HostingPlatformKey::from_cli_flag(flag)
            .ok_or_else(|| ConfigError::UnknownKey(flag.to_string()))?;
        self.set(key, raw, ConfigSource::Cli)
    }

    pub fn resolve(self) -> Result<HostingPlatformConfig, ConfigError> {
        let mut enabled = false;
        let mut tenant_id = None;
        let mut service_domain = None;
        let mut service_peer = None;
        let mut data_location = None;
        let mut saw_other = false;
        for (key, raw) in self.entries {
            match key {
                HostingPlatformKey::Enabled => {
                    enabled = match raw.as_str() {
                        "true" => true,
                        "false" => false,
                        _ => {
                            return Err(ConfigError::InvalidValue {
                                key: key.name(),
                                reason: "must be true or false",
                            });
                        }
                    };
                }
                HostingPlatformKey::TenantId => {
                    saw_other = true;
                    tenant_id = Some(parse_config_hex16(key, &raw)?);
                }
                HostingPlatformKey::ServiceDomain => {
                    saw_other = true;
                    service_domain = Some(parse_config_hex16(key, &raw)?);
                }
                HostingPlatformKey::ServicePeer => {
                    saw_other = true;
                    service_peer = Some(parse_config_hex16(key, &raw)?);
                }
                HostingPlatformKey::DataLocation => {
                    saw_other = true;
                    data_location = Some(raw);
                }
            }
        }
        if !enabled {
            if saw_other {
                return Err(ConfigError::InvalidValue {
                    key: "platform_enable",
                    reason: "platform settings require explicit platform_enable=true",
                });
            }
            return Ok(HostingPlatformConfig::disabled());
        }
        let tenant_id = tenant_id.ok_or(ConfigError::InvalidValue {
            key: "platform_tenant",
            reason: "required when platform mode is enabled",
        })?;
        let domain = service_domain.ok_or(ConfigError::InvalidValue {
            key: "platform_service_domain",
            reason: "required when platform mode is enabled",
        })?;
        let peer = service_peer.ok_or(ConfigError::InvalidValue {
            key: "platform_service_peer",
            reason: "required when platform mode is enabled",
        })?;
        let location = data_location.ok_or(ConfigError::InvalidValue {
            key: "platform_data_location",
            reason: "required when platform mode is enabled",
        })?;
        HostingPlatformConfig::explicit(tenant_id, Subject::new(domain, peer), location)
    }
}

fn parse_config_hex16(key: HostingPlatformKey, raw: &str) -> Result<[u8; 16], ConfigError> {
    if raw.len() != 32 {
        return Err(ConfigError::InvalidValue {
            key: key.name(),
            reason: "must be exactly 32 hex characters",
        });
    }
    let mut out = [0u8; 16];
    for (index, pair) in raw.as_bytes().chunks_exact(2).enumerate() {
        let high = hex_nibble(pair[0]).ok_or(ConfigError::InvalidValue {
            key: key.name(),
            reason: "must contain only hex characters",
        })?;
        let low = hex_nibble(pair[1]).ok_or(ConfigError::InvalidValue {
            key: key.name(),
            reason: "must contain only hex characters",
        })?;
        out[index] = (high << 4) | low;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeKey {
    Concurrency,
    SampleIntervalMs,
    ShutdownTimeoutMs,
}

impl RuntimeKey {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Concurrency => "concurrency",
            Self::SampleIntervalMs => "sample_interval_ms",
            Self::ShutdownTimeoutMs => "shutdown_timeout_ms",
        }
    }

    pub const fn cli_flag(self) -> &'static str {
        match self {
            Self::Concurrency => "--concurrency",
            Self::SampleIntervalMs => "--sample-ms",
            Self::ShutdownTimeoutMs => "--shutdown-ms",
        }
    }

    pub fn from_cli_flag(flag: &str) -> Option<Self> {
        match flag {
            "--concurrency" => Some(Self::Concurrency),
            "--sample-ms" => Some(Self::SampleIntervalMs),
            "--shutdown-ms" => Some(Self::ShutdownTimeoutMs),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum RuntimeValue {
    Concurrency(usize),
    SampleIntervalMs(u64),
    ShutdownTimeoutMs(u64),
}

/// Validated explicit runtime overrides. Only defaults and CLI are supported
/// sources; duplicate keys and implicit environment/file overrides are rejected.
#[derive(Debug, Clone, Default)]
pub struct RuntimeOverrides {
    entries: Vec<(RuntimeKey, RuntimeValue)>,
}

impl RuntimeOverrides {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(
        &mut self,
        key: RuntimeKey,
        raw: &str,
        source: ConfigSource,
    ) -> Result<(), ConfigError> {
        if !source.is_supported() {
            return Err(ConfigError::UnsupportedSource(source));
        }
        if self.entries.iter().any(|(existing, _)| *existing == key) {
            return Err(ConfigError::DuplicateKey(key.name()));
        }
        if raw.is_empty() {
            return Err(ConfigError::InvalidValue {
                key: key.name(),
                reason: "empty value",
            });
        }
        let value = match key {
            RuntimeKey::Concurrency => {
                let parsed = raw
                    .parse::<usize>()
                    .map_err(|_| ConfigError::InvalidValue {
                        key: key.name(),
                        reason: "must be an integer in 1..=100000",
                    })?;
                if parsed == 0 || parsed > DEFAULT_RUNTIME_MAX_CONCURRENCY {
                    return Err(ConfigError::InvalidValue {
                        key: key.name(),
                        reason: "must be in 1..=100000",
                    });
                }
                RuntimeValue::Concurrency(parsed)
            }
            RuntimeKey::SampleIntervalMs => RuntimeValue::SampleIntervalMs(parse_millis(key, raw)?),
            RuntimeKey::ShutdownTimeoutMs => {
                RuntimeValue::ShutdownTimeoutMs(parse_millis(key, raw)?)
            }
        };
        self.entries.push((key, value));
        Ok(())
    }

    pub fn apply_cli_flag(&mut self, flag: &str, raw: &str) -> Result<(), ConfigError> {
        let key = RuntimeKey::from_cli_flag(flag)
            .ok_or_else(|| ConfigError::UnknownKey(flag.to_string()))?;
        self.set(key, raw, ConfigSource::Cli)
    }

    pub fn resolve(&self, defaults: RuntimeConfig) -> Result<RuntimeConfig, ConfigError> {
        defaults.validate()?;
        let mut config = defaults;
        for (_, value) in &self.entries {
            match value {
                RuntimeValue::Concurrency(value) => config.concurrency = *value,
                RuntimeValue::SampleIntervalMs(value) => {
                    config.sample_interval = Duration::from_millis(*value);
                }
                RuntimeValue::ShutdownTimeoutMs(value) => {
                    config.shutdown_timeout = Duration::from_millis(*value);
                }
            }
        }
        config.validate()?;
        Ok(config)
    }
}

fn parse_millis(key: RuntimeKey, raw: &str) -> Result<u64, ConfigError> {
    let parsed = raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
        key: key.name(),
        reason: "must be a positive integer",
    })?;
    if parsed == 0 {
        return Err(ConfigError::InvalidValue {
            key: key.name(),
            reason: "must be greater than zero",
        });
    }
    Ok(parsed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopHttpConfig {
    pub max_body: usize,
    pub max_headers: usize,
    pub max_connections: usize,
    pub max_in_flight_requests: usize,
    pub request_timeout: Duration,
    pub drain_timeout: Duration,
    pub runtime_stop_timeout: Duration,
    pub discovery_drain_timeout: Duration,
    pub connection_read_timeout: Duration,
    pub close_drain_timeout: Duration,
}

impl DesktopHttpConfig {
    pub const DEFAULT: Self = Self {
        max_body: 16_384,
        max_headers: 8_192,
        max_connections: 32,
        max_in_flight_requests: 16,
        request_timeout: Duration::from_secs(2),
        drain_timeout: Duration::from_secs(1),
        runtime_stop_timeout: Duration::from_secs(10),
        discovery_drain_timeout: Duration::from_secs(1),
        connection_read_timeout: Duration::from_secs(30),
        close_drain_timeout: Duration::from_millis(100),
    };

    pub fn validate(&self) -> Result<(), ConfigError> {
        let checks = [
            (self.max_body > 0, "max_body"),
            (self.max_headers > 0, "max_headers"),
            (self.max_connections > 0, "max_connections"),
            (
                self.max_in_flight_requests > 0
                    && self.max_in_flight_requests <= self.max_connections,
                "max_in_flight_requests",
            ),
            (!self.request_timeout.is_zero(), "request_timeout"),
            (!self.drain_timeout.is_zero(), "drain_timeout"),
            (!self.runtime_stop_timeout.is_zero(), "runtime_stop_timeout"),
            (
                !self.discovery_drain_timeout.is_zero(),
                "discovery_drain_timeout",
            ),
            (
                !self.connection_read_timeout.is_zero(),
                "connection_read_timeout",
            ),
            (!self.close_drain_timeout.is_zero(), "close_drain_timeout"),
        ];
        for (ok, key) in checks {
            if !ok {
                return Err(ConfigError::InvalidValue {
                    key,
                    reason: "must be positive and consistent",
                });
            }
        }
        Ok(())
    }
}

impl Default for DesktopHttpConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuildProfile {
    Minimal,
    Messaging,
    Transfer,
    Headless,
    Desktop,
    Mobile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Component {
    ProtocolCodec,
    DomainKernel,
    AtomicPersistence,
    Messaging,
    Transfer,
    NetworkTls,
    SqliteStorage,
    HeadlessDaemon,
    DesktopHttp,
    MobileSnapshot,
}

impl Component {
    pub const fn name(self) -> &'static str {
        match self {
            Self::ProtocolCodec => "protocol_codec",
            Self::DomainKernel => "domain_kernel",
            Self::AtomicPersistence => "atomic_persistence",
            Self::Messaging => "messaging",
            Self::Transfer => "transfer",
            Self::NetworkTls => "network_tls",
            Self::SqliteStorage => "sqlite_storage",
            Self::HeadlessDaemon => "headless_daemon",
            Self::DesktopHttp => "desktop_http",
            Self::MobileSnapshot => "mobile_snapshot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecurityGuarantee {
    TlsIdentityVerification,
    BindingRevocation,
    AtomicPersistence,
}

impl SecurityGuarantee {
    pub const fn name(self) -> &'static str {
        match self {
            Self::TlsIdentityVerification => "tls_identity_verification",
            Self::BindingRevocation => "binding_revocation",
            Self::AtomicPersistence => "atomic_persistence",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildProfileDef {
    pub profile: BuildProfile,
    pub components: &'static [Component],
    pub security: &'static [SecurityGuarantee],
}

impl BuildProfileDef {
    pub fn summary_line(&self) -> String {
        let components: Vec<&str> = self.components.iter().map(|item| item.name()).collect();
        let security: Vec<&str> = self.security.iter().map(|item| item.name()).collect();
        format!(
            "profile={} components={} security={}",
            self.profile.name(),
            components.join(","),
            security.join(",")
        )
    }
}

const SECURITY_BASE: &[SecurityGuarantee] = &[
    SecurityGuarantee::BindingRevocation,
    SecurityGuarantee::AtomicPersistence,
];
const SECURITY_NETWORK: &[SecurityGuarantee] = &[
    SecurityGuarantee::TlsIdentityVerification,
    SecurityGuarantee::BindingRevocation,
    SecurityGuarantee::AtomicPersistence,
];

const MINIMAL_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
];
const MESSAGING_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
    Component::NetworkTls,
    Component::SqliteStorage,
    Component::Messaging,
];
const TRANSFER_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
    Component::NetworkTls,
    Component::SqliteStorage,
    Component::Messaging,
    Component::Transfer,
];
const HEADLESS_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
    Component::NetworkTls,
    Component::SqliteStorage,
    Component::Messaging,
    Component::Transfer,
    Component::HeadlessDaemon,
];
const DESKTOP_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
    Component::NetworkTls,
    Component::SqliteStorage,
    Component::Messaging,
    Component::Transfer,
    Component::HeadlessDaemon,
    Component::DesktopHttp,
];
const MOBILE_COMPONENTS: &[Component] = &[
    Component::ProtocolCodec,
    Component::DomainKernel,
    Component::AtomicPersistence,
    Component::SqliteStorage,
    Component::MobileSnapshot,
];

pub const BUILD_PROFILES: [BuildProfileDef; 6] = [
    BuildProfileDef {
        profile: BuildProfile::Minimal,
        components: MINIMAL_COMPONENTS,
        security: SECURITY_BASE,
    },
    BuildProfileDef {
        profile: BuildProfile::Messaging,
        components: MESSAGING_COMPONENTS,
        security: SECURITY_NETWORK,
    },
    BuildProfileDef {
        profile: BuildProfile::Transfer,
        components: TRANSFER_COMPONENTS,
        security: SECURITY_NETWORK,
    },
    BuildProfileDef {
        profile: BuildProfile::Headless,
        components: HEADLESS_COMPONENTS,
        security: SECURITY_NETWORK,
    },
    BuildProfileDef {
        profile: BuildProfile::Desktop,
        components: DESKTOP_COMPONENTS,
        security: SECURITY_NETWORK,
    },
    BuildProfileDef {
        profile: BuildProfile::Mobile,
        components: MOBILE_COMPONENTS,
        security: SECURITY_BASE,
    },
];

impl BuildProfile {
    pub const ALL: [Self; 6] = [
        Self::Minimal,
        Self::Messaging,
        Self::Transfer,
        Self::Headless,
        Self::Desktop,
        Self::Mobile,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Messaging => "messaging",
            Self::Transfer => "transfer",
            Self::Headless => "headless",
            Self::Desktop => "desktop",
            Self::Mobile => "mobile",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.name() == name)
    }

    pub const fn definition(self) -> BuildProfileDef {
        match self {
            Self::Minimal => BUILD_PROFILES[0],
            Self::Messaging => BUILD_PROFILES[1],
            Self::Transfer => BUILD_PROFILES[2],
            Self::Headless => BUILD_PROFILES[3],
            Self::Desktop => BUILD_PROFILES[4],
            Self::Mobile => BUILD_PROFILES[5],
        }
    }

    pub fn summary_line(self) -> String {
        self.definition().summary_line()
    }
}

/// Typed business capability profile bound to a bounded control frame size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityProfile {
    pub name: &'static str,
    pub enabled: &'static [&'static str],
    pub required: &'static [&'static str],
    pub max_control: u32,
}

pub const CAPABILITY_MESSAGING: CapabilityProfile = CapabilityProfile {
    name: "messaging",
    enabled: &["durable_receipt", "envelope"],
    required: &[],
    max_control: DEFAULT_MAX_CONTROL,
};

pub const CAPABILITY_GROUP: CapabilityProfile = CapabilityProfile {
    name: "group",
    enabled: &["durable_receipt", "envelope", "group_v1"],
    required: &[],
    max_control: DEFAULT_MAX_CONTROL,
};

pub const CAPABILITY_RUNTIME: CapabilityProfile = CapabilityProfile {
    name: "runtime",
    enabled: &[
        "durable_receipt",
        "envelope",
        "file_v1",
        "group_v1",
        "resource_ref_v1",
        "route_epoch",
    ],
    required: &[],
    max_control: DEFAULT_MAX_CONTROL,
};

pub const CAPABILITY_FILE_SEND: CapabilityProfile = CapabilityProfile {
    name: "file_send",
    enabled: &[
        "durable_receipt",
        "envelope",
        "file_v1",
        "group_v1",
        "resource_ref_v1",
        "route_epoch",
    ],
    required: &["file_v1"],
    max_control: DEFAULT_MAX_CONTROL,
};

pub const CAPABILITY_FILE_TRANSFER: CapabilityProfile = CapabilityProfile {
    name: "file_transfer",
    enabled: &["durable_receipt", "envelope", "file_v1", "route_epoch"],
    required: &["file_v1"],
    max_control: DEFAULT_MAX_CONTROL,
};
