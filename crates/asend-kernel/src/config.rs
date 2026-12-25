use std::fmt;
use std::time::Duration;

pub const MESSAGES_SCHEMA_VERSION: u32 = 1;
pub const FILES_SCHEMA_VERSION: u32 = 1;

pub const MESSAGES_DB_FILE: &str = "messages.db";
pub const FILES_DB_FILE: &str = "files.sqlite";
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
pub const DEFAULT_BUSINESS_READ_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_DATA_TIMEOUT: Duration = Duration::from_secs(30);
pub const BUSINESS_READ_CHUNK: usize = 8192;
pub const DATA_READ_CHUNK: usize = 8192;
pub const DEFAULT_DATA_HANDSHAKE_LIMIT: usize = 8;

pub const DEFAULT_PAIRING_WINDOW: Duration = Duration::from_secs(120);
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
