use std::fmt::Display;
use std::path::Path;
use std::sync::Arc;

use rusqlite::types::Value;
use rusqlite::{
    params, params_from_iter, Connection, OpenFlags, OptionalExtension, TransactionBehavior,
};
use serde::Serialize;

use asend_kernel::config::{
    DEFAULT_STORAGE_BUSY_TIMEOUT, DEFAULT_STORAGE_QUEUE_CAPACITY, HOSTING_SCHEMA_VERSION,
};
use asend_kernel::{
    blake3_32, HostNode, HostedObject, HostedReplica, HostingAssignment, HostingAssignmentState,
    HostingContribution, HostingContributionState, HostingError, HostingEvent, HostingEventKind,
    HostingGrant, HostingGrantKind, HostingGrantState, HostingLease, HostingLeaseState,
    HostingNodeState, HostingObjectState, HostingProviderKind, HostingRemoteRequestRecord,
    HostingRemoteResultClass, HostingReplicaState, HostingRepository, HostingResourceLedger,
    HostingResourceScope, HostingTargetKind, HostingTenantScope, Subject,
};

use crate::schema::{self, SchemaError, SchemaMigration};
use crate::sqlite_io::{SqliteQueueError, SqliteReader, SqliteWriter};

struct HostingDatabase {
    writer: Option<SqliteWriter>,
    reader: SqliteReader,
    read_only: bool,
}

impl HostingDatabase {
    fn write<T, F>(&self, operation: F) -> Result<T, HostingError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, HostingError> + Send + 'static,
    {
        if self.read_only {
            return Err(HostingError::ReadOnly);
        }
        let writer = self.writer.as_ref().ok_or(HostingError::ReadOnly)?;
        writer.execute(operation).map_err(|error| match error {
            SqliteQueueError::Busy => HostingError::Busy,
            SqliteQueueError::Closed => HostingError::Storage("write worker is closed".to_string()),
            SqliteQueueError::Operation(error) => error,
        })
    }

    fn read<T, F>(&self, operation: F) -> Result<T, HostingError>
    where
        F: FnOnce(&Connection) -> Result<T, HostingError>,
    {
        self.reader.execute(operation)
    }
}

#[derive(Clone)]
pub struct HostingManager {
    db: Arc<HostingDatabase>,
}

impl HostingManager {
    pub fn open(db_path: &Path) -> Result<Self, HostingError> {
        Self::open_with_queue_capacity(db_path, DEFAULT_STORAGE_QUEUE_CAPACITY)
    }

    pub fn open_with_queue_capacity(db_path: &Path, capacity: usize) -> Result<Self, HostingError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| HostingError::Storage(error.to_string()))?;
            }
        }
        let mut conn = Connection::open(db_path).map_err(storage)?;
        conn.busy_timeout(DEFAULT_STORAGE_BUSY_TIMEOUT)
            .map_err(storage)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(storage)?;
        schema::initialize_or_migrate(
            &mut conn,
            HOSTING_SCHEMA_VERSION,
            HOSTING_SCHEMA_SQL,
            HOSTING_TABLES,
            HOSTING_MIGRATIONS,
        )
        .map_err(map_schema_error)?;
        let reader = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(storage)?;
        reader
            .busy_timeout(DEFAULT_STORAGE_BUSY_TIMEOUT)
            .map_err(storage)?;
        reader
            .execute_batch("PRAGMA query_only=ON;")
            .map_err(storage)?;
        schema::verify_existing(&reader, HOSTING_SCHEMA_VERSION, HOSTING_TABLES)
            .map_err(map_schema_error)?;
        let writer = SqliteWriter::spawn(conn, capacity).map_err(HostingError::Storage)?;
        Ok(Self {
            db: Arc::new(HostingDatabase {
                writer: Some(writer),
                reader: SqliteReader::new(reader),
                read_only: false,
            }),
        })
    }

    pub fn open_read_only(db_path: &Path) -> Result<Self, HostingError> {
        let reader = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(storage)?;
        reader
            .busy_timeout(DEFAULT_STORAGE_BUSY_TIMEOUT)
            .map_err(storage)?;
        reader
            .execute_batch("PRAGMA query_only=ON;")
            .map_err(storage)?;
        schema::verify_existing(&reader, HOSTING_SCHEMA_VERSION, HOSTING_TABLES)
            .map_err(map_schema_error)?;
        Ok(Self {
            db: Arc::new(HostingDatabase {
                writer: None,
                reader: SqliteReader::new(reader),
                read_only: true,
            }),
        })
    }
}

const HOSTING_SCHEMA_SQL: &str = "
CREATE TABLE hosting_nodes (
    node_id BLOB PRIMARY KEY,
    endpoint_id BLOB NOT NULL,
    service_domain BLOB NOT NULL,
    service_peer BLOB NOT NULL,
    provider_kind TEXT NOT NULL,
    tenant_id BLOB,
    instance_generation INTEGER NOT NULL,
    capabilities_json TEXT NOT NULL,
    state TEXT NOT NULL,
    last_seen_ms INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_grants (
    grant_id BLOB PRIMARY KEY,
    kind TEXT NOT NULL,
    issuer_domain BLOB NOT NULL,
    issuer_peer BLOB NOT NULL,
    subject_node BLOB NOT NULL,
    group_id BLOB,
    actions_json TEXT NOT NULL,
    storage_limit_bytes INTEGER NOT NULL,
    bandwidth_limit_bps INTEGER NOT NULL,
    retention_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    device_generation INTEGER NOT NULL,
    instance_generation INTEGER NOT NULL,
    parent_grant_id BLOB,
    device_parent_grant_id BLOB,
    tenant_id BLOB,
    state TEXT NOT NULL,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_assignments (
    assignment_id BLOB PRIMARY KEY,
    group_id BLOB NOT NULL,
    node_id BLOB NOT NULL,
    provider_kind TEXT NOT NULL,
    tenant_id BLOB,
    actions_json TEXT NOT NULL,
    state TEXT NOT NULL,
    lease_id BLOB,
    lease_until_ms INTEGER NOT NULL,
    writer_generation INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    quota_bytes INTEGER NOT NULL,
    used_bytes INTEGER NOT NULL,
    retention_until_ms INTEGER NOT NULL,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_leases (
    lease_id BLOB PRIMARY KEY,
    assignment_id BLOB NOT NULL,
    owner_node_id BLOB NOT NULL,
    writer_generation INTEGER NOT NULL,
    state TEXT NOT NULL,
    acquired_ms INTEGER NOT NULL,
    renewed_ms INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    tenant_id BLOB,
    blocked_reason TEXT,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosted_objects (
    object_id BLOB PRIMARY KEY,
    manifest_id BLOB NOT NULL,
    final_digest BLOB NOT NULL,
    size_bytes INTEGER NOT NULL,
    group_id BLOB NOT NULL,
    source_domain BLOB NOT NULL,
    source_peer BLOB NOT NULL,
    assignment_id BLOB NOT NULL,
    state TEXT NOT NULL,
    retention_until_ms INTEGER NOT NULL,
    replica_count INTEGER NOT NULL,
    verified_at_ms INTEGER,
    revision INTEGER NOT NULL,
    tenant_id BLOB,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosted_replicas (
    replica_id BLOB PRIMARY KEY,
    object_id BLOB NOT NULL,
    node_id BLOB NOT NULL,
    storage_ref TEXT NOT NULL,
    bytes_verified INTEGER NOT NULL,
    state TEXT NOT NULL,
    verified_at_ms INTEGER,
    revision INTEGER NOT NULL,
    tenant_id BLOB,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_events (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    actor_domain BLOB NOT NULL,
    actor_peer BLOB NOT NULL,
    service_domain BLOB,
    service_peer BLOB,
    target_kind TEXT NOT NULL,
    target_id BLOB NOT NULL,
    result_code TEXT NOT NULL,
    revision INTEGER NOT NULL,
    tenant_id BLOB,
    at_ms INTEGER NOT NULL
);
CREATE TABLE hosting_operations (
    operation_id TEXT PRIMARY KEY,
    entity_kind TEXT NOT NULL,
    entity_id BLOB NOT NULL,
    request_hash TEXT NOT NULL,
    created_ms INTEGER NOT NULL
);
CREATE TABLE hosting_resource_ledger (
    ledger_id BLOB PRIMARY KEY,
    scope_kind TEXT NOT NULL,
    scope_id BLOB NOT NULL,
    tenant_id BLOB,
    window_started_ms INTEGER NOT NULL,
    used_bytes INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_contributions (
    contribution_id BLOB PRIMARY KEY,
    object_id BLOB NOT NULL,
    assignment_id BLOB NOT NULL,
    group_id BLOB NOT NULL,
    node_id BLOB NOT NULL,
    member_domain BLOB NOT NULL,
    member_peer BLOB NOT NULL,
    tenant_id BLOB,
    max_bandwidth_bps INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    uploaded_bytes INTEGER NOT NULL,
    state TEXT NOT NULL,
    revision INTEGER NOT NULL,
    operation_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE hosting_remote_requests (
    tenant_id BLOB NOT NULL,
    operation_id TEXT NOT NULL,
    request_id BLOB NOT NULL,
    request_digest BLOB NOT NULL,
    replay_nonce BLOB NOT NULL,
    result_class TEXT NOT NULL,
    result_code TEXT NOT NULL,
    revision INTEGER,
    state TEXT,
    created_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    PRIMARY KEY (tenant_id, operation_id)
);
CREATE INDEX idx_hosting_nodes_tenant ON hosting_nodes(tenant_id);
CREATE INDEX idx_hosting_grants_tenant_node_group
    ON hosting_grants(tenant_id, subject_node, group_id);
CREATE INDEX idx_hosting_assignments_tenant_group_node
    ON hosting_assignments(tenant_id, group_id, node_id);
CREATE INDEX idx_hosting_leases_tenant_assignment
    ON hosting_leases(tenant_id, assignment_id);
CREATE INDEX idx_hosting_objects_tenant_group_assignment
    ON hosted_objects(tenant_id, group_id, assignment_id);
CREATE INDEX idx_hosting_replicas_tenant_object
    ON hosted_replicas(tenant_id, object_id);
CREATE INDEX idx_hosting_events_tenant ON hosting_events(tenant_id, event_id);
CREATE UNIQUE INDEX idx_hosting_resource_ledger_scope
    ON hosting_resource_ledger(scope_kind, scope_id);
CREATE INDEX idx_hosting_resource_ledger_tenant
    ON hosting_resource_ledger(tenant_id, scope_kind);
CREATE INDEX idx_hosting_contributions_tenant_object
    ON hosting_contributions(tenant_id, object_id);
CREATE UNIQUE INDEX idx_hosting_remote_requests_nonce
    ON hosting_remote_requests(tenant_id, replay_nonce);
";

const HOSTING_V1_TABLES: &[&str] = &[
    "hosting_nodes",
    "hosting_grants",
    "hosting_assignments",
    "hosting_leases",
    "hosted_objects",
    "hosted_replicas",
    "hosting_events",
    "hosting_operations",
    "hosting_resource_ledger",
    "hosting_contributions",
];

const HOSTING_TABLES: &[&str] = &[
    "hosting_nodes",
    "hosting_grants",
    "hosting_assignments",
    "hosting_leases",
    "hosted_objects",
    "hosted_replicas",
    "hosting_events",
    "hosting_operations",
    "hosting_resource_ledger",
    "hosting_contributions",
    "hosting_remote_requests",
];

const HOSTING_MIGRATION_V1_TO_V2_SQL: &str = "
CREATE TABLE IF NOT EXISTS hosting_remote_requests (
    tenant_id BLOB NOT NULL,
    operation_id TEXT NOT NULL,
    request_id BLOB NOT NULL,
    request_digest BLOB NOT NULL,
    replay_nonce BLOB NOT NULL,
    result_class TEXT NOT NULL,
    result_code TEXT NOT NULL,
    revision INTEGER,
    state TEXT,
    created_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    PRIMARY KEY (tenant_id, operation_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_hosting_remote_requests_nonce
    ON hosting_remote_requests(tenant_id, replay_nonce);
";

const HOSTING_MIGRATIONS: &[SchemaMigration] = &[SchemaMigration {
    from: 1,
    to: 2,
    required_source_tables: HOSTING_V1_TABLES,
    sql: HOSTING_MIGRATION_V1_TO_V2_SQL,
}];

fn map_schema_error(error: SchemaError) -> HostingError {
    match error {
        SchemaError::Sqlite(error) => HostingError::Storage(error),
        SchemaError::Unsupported { found, expected } => {
            HostingError::SchemaUnsupported { found, expected }
        }
        SchemaError::MissingTable(table) => {
            HostingError::Storage(format!("invalid schema: missing table {table}"))
        }
    }
}

fn storage(error: impl Display) -> HostingError {
    HostingError::Storage(error.to_string())
}

fn value_hash<T: Serialize>(value: &T) -> Result<String, HostingError> {
    let bytes = serde_json::to_vec(value).map_err(storage)?;
    Ok(blake3_32(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn parse_u64(value: i64, field: &str) -> Result<u64, HostingError> {
    u64::try_from(value).map_err(|_| HostingError::Storage(format!("invalid {field}")))
}

fn parse_u32(value: i64, field: &str) -> Result<u32, HostingError> {
    u32::try_from(value).map_err(|_| HostingError::Storage(format!("invalid {field}")))
}

fn parse_id16(value: Vec<u8>, field: &str) -> Result<[u8; 16], HostingError> {
    value
        .try_into()
        .map_err(|_| HostingError::Storage(format!("invalid {field}")))
}

fn parse_optional_id16(
    value: Option<Vec<u8>>,
    field: &str,
) -> Result<Option<[u8; 16]>, HostingError> {
    value.map(|bytes| parse_id16(bytes, field)).transpose()
}

fn parse_id32(value: Vec<u8>, field: &str) -> Result<[u8; 32], HostingError> {
    value
        .try_into()
        .map_err(|_| HostingError::Storage(format!("invalid {field}")))
}

fn parse_json_strings(value: String, field: &str) -> Result<Vec<String>, HostingError> {
    serde_json::from_str(&value).map_err(|_| HostingError::Storage(format!("invalid {field}")))
}

fn parse_enum<T>(value: Option<T>, field: &'static str) -> Result<T, HostingError> {
    value.ok_or_else(|| HostingError::Storage(format!("invalid {field}")))
}

fn tenant_filter(
    scope: HostingTenantScope,
    clauses: &mut Vec<&'static str>,
    values: &mut Vec<Value>,
) -> Result<(), HostingError> {
    scope.validate()?;
    match scope {
        HostingTenantScope::Any => {}
        HostingTenantScope::SelfHosted => clauses.push("tenant_id IS NULL"),
        HostingTenantScope::Tenant(id) => {
            clauses.push("tenant_id = ?");
            values.push(Value::Blob(id.to_vec()));
        }
    }
    Ok(())
}

fn push_blob_filter(
    column: &'static str,
    value: Option<[u8; 16]>,
    clauses: &mut Vec<&'static str>,
    values: &mut Vec<Value>,
) {
    if let Some(id) = value {
        clauses.push(column);
        values.push(Value::Blob(id.to_vec()));
    }
}

fn select_sql(base: &str, order: &str, clauses: &[&'static str]) -> String {
    let filter = if clauses.is_empty() {
        "1=1".to_string()
    } else {
        clauses.join(" AND ")
    };
    format!("{base} WHERE {filter} ORDER BY {order}")
}

fn operation_seen(
    conn: &Connection,
    operation_id: &str,
    entity_kind: &str,
    entity_id: [u8; 16],
    request_hash: &str,
) -> Result<bool, HostingError> {
    let existing: Option<(String, Vec<u8>, String)> = conn
        .query_row(
            "SELECT entity_kind, entity_id, request_hash
             FROM hosting_operations WHERE operation_id=?1",
            params![operation_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(storage)?;
    match existing {
        Some((kind, id, hash)) => {
            let id = parse_id16(id, "operation entity_id")?;
            if kind == entity_kind && id == entity_id && hash == request_hash {
                Ok(true)
            } else {
                Err(HostingError::OperationConflict)
            }
        }
        None => Ok(false),
    }
}

fn record_operation(
    conn: &Connection,
    operation_id: &str,
    entity_kind: &str,
    entity_id: [u8; 16],
    request_hash: &str,
    created_ms: u64,
) -> Result<(), HostingError> {
    conn.execute(
        "INSERT INTO hosting_operations
             (operation_id, entity_kind, entity_id, request_hash, created_ms)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            operation_id,
            entity_kind,
            entity_id.as_slice(),
            request_hash,
            created_ms as i64
        ],
    )
    .map_err(storage)?;
    Ok(())
}

type NodeRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    Option<Vec<u8>>,
    i64,
    String,
    String,
    i64,
    i64,
    String,
    i64,
    i64,
);

const NODE_COLUMNS: &str = "node_id, endpoint_id, service_domain, service_peer, provider_kind, tenant_id, instance_generation, capabilities_json, state, last_seen_ms, revision, operation_id, created_ms, updated_ms";

fn node_from_raw(raw: NodeRaw) -> Result<HostNode, HostingError> {
    let (
        node_id,
        endpoint_id,
        service_domain,
        service_peer,
        provider_kind,
        tenant_id,
        instance_generation,
        capabilities_json,
        state,
        last_seen_ms,
        revision,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let node = HostNode {
        node_id: parse_id16(node_id, "node_id")?,
        endpoint_id: parse_id32(endpoint_id, "endpoint_id")?,
        service_subject: Subject::new(
            parse_id16(service_domain, "service_domain")?,
            parse_id16(service_peer, "service_peer")?,
        ),
        provider_kind: parse_enum(HostingProviderKind::parse(&provider_kind), "provider_kind")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        instance_generation: parse_u64(instance_generation, "instance_generation")?,
        capabilities: parse_json_strings(capabilities_json, "capabilities_json")?,
        state: parse_enum(HostingNodeState::parse(&state), "node state")?,
        last_seen_ms: parse_u64(last_seen_ms, "last_seen_ms")?,
        revision: parse_u64(revision, "revision")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    node.validate()?;
    Ok(node)
}

fn load_node_conn(conn: &Connection, node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError> {
    let sql = format!("SELECT {NODE_COLUMNS} FROM hosting_nodes WHERE node_id=?1");
    let raw: Option<NodeRaw> = conn
        .query_row(&sql, params![node_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(node_from_raw).transpose()
}

type GrantRaw = (
    Vec<u8>,
    String,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Option<Vec<u8>>,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    String,
    String,
    i64,
    i64,
);

const GRANT_COLUMNS: &str = "grant_id, kind, issuer_domain, issuer_peer, subject_node, group_id, actions_json, storage_limit_bytes, bandwidth_limit_bps, retention_ms, expires_at_ms, revision, device_generation, instance_generation, parent_grant_id, device_parent_grant_id, tenant_id, state, operation_id, created_ms, updated_ms";

fn grant_from_raw(raw: GrantRaw) -> Result<HostingGrant, HostingError> {
    let (
        grant_id,
        kind,
        issuer_domain,
        issuer_peer,
        subject_node,
        group_id,
        actions_json,
        storage_limit_bytes,
        bandwidth_limit_bps,
        retention_ms,
        expires_at_ms,
        revision,
        device_generation,
        instance_generation,
        parent_grant_id,
        device_parent_grant_id,
        tenant_id,
        state,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let grant = HostingGrant {
        grant_id: parse_id16(grant_id, "grant_id")?,
        kind: parse_enum(HostingGrantKind::parse(&kind), "grant kind")?,
        issuer: Subject::new(
            parse_id16(issuer_domain, "issuer_domain")?,
            parse_id16(issuer_peer, "issuer_peer")?,
        ),
        subject_node: parse_id16(subject_node, "subject_node")?,
        group_id: parse_optional_id16(group_id, "group_id")?,
        actions: parse_json_strings(actions_json, "actions_json")?,
        storage_limit_bytes: parse_u64(storage_limit_bytes, "storage_limit_bytes")?,
        bandwidth_limit_bps: parse_u64(bandwidth_limit_bps, "bandwidth_limit_bps")?,
        retention_ms: parse_u64(retention_ms, "retention_ms")?,
        expires_at_ms: parse_u64(expires_at_ms, "expires_at_ms")?,
        revision: parse_u64(revision, "revision")?,
        device_generation: parse_u64(device_generation, "device_generation")?,
        instance_generation: parse_u64(instance_generation, "instance_generation")?,
        parent_grant_id: parse_optional_id16(parent_grant_id, "parent_grant_id")?,
        device_parent_grant_id: parse_optional_id16(
            device_parent_grant_id,
            "device_parent_grant_id",
        )?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        state: parse_enum(HostingGrantState::parse(&state), "grant state")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    grant.validate()?;
    Ok(grant)
}

fn load_grant_conn(
    conn: &Connection,
    grant_id: [u8; 16],
) -> Result<Option<HostingGrant>, HostingError> {
    let sql = format!("SELECT {GRANT_COLUMNS} FROM hosting_grants WHERE grant_id=?1");
    let raw: Option<GrantRaw> = conn
        .query_row(&sql, params![grant_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
                row.get(14)?,
                row.get(15)?,
                row.get(16)?,
                row.get(17)?,
                row.get(18)?,
                row.get(19)?,
                row.get(20)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(grant_from_raw).transpose()
}

type AssignmentRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    Option<Vec<u8>>,
    String,
    String,
    Option<Vec<u8>>,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    String,
    i64,
    i64,
);

const ASSIGNMENT_COLUMNS: &str = "assignment_id, group_id, node_id, provider_kind, tenant_id, actions_json, state, lease_id, lease_until_ms, writer_generation, revision, quota_bytes, used_bytes, retention_until_ms, operation_id, created_ms, updated_ms";

fn assignment_from_raw(raw: AssignmentRaw) -> Result<HostingAssignment, HostingError> {
    let (
        assignment_id,
        group_id,
        node_id,
        provider_kind,
        tenant_id,
        actions_json,
        state,
        lease_id,
        lease_until_ms,
        writer_generation,
        revision,
        quota_bytes,
        used_bytes,
        retention_until_ms,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let assignment = HostingAssignment {
        assignment_id: parse_id16(assignment_id, "assignment_id")?,
        group_id: parse_id16(group_id, "group_id")?,
        node_id: parse_id16(node_id, "node_id")?,
        provider_kind: parse_enum(HostingProviderKind::parse(&provider_kind), "provider_kind")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        actions: parse_json_strings(actions_json, "actions_json")?,
        state: parse_enum(HostingAssignmentState::parse(&state), "assignment state")?,
        lease_id: parse_optional_id16(lease_id, "lease_id")?,
        lease_until_ms: parse_u64(lease_until_ms, "lease_until_ms")?,
        writer_generation: parse_u64(writer_generation, "writer_generation")?,
        revision: parse_u64(revision, "revision")?,
        quota_bytes: parse_u64(quota_bytes, "quota_bytes")?,
        used_bytes: parse_u64(used_bytes, "used_bytes")?,
        retention_until_ms: parse_u64(retention_until_ms, "retention_until_ms")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    assignment.validate()?;
    Ok(assignment)
}

fn load_assignment_conn(
    conn: &Connection,
    assignment_id: [u8; 16],
) -> Result<Option<HostingAssignment>, HostingError> {
    let sql =
        format!("SELECT {ASSIGNMENT_COLUMNS} FROM hosting_assignments WHERE assignment_id=?1");
    let raw: Option<AssignmentRaw> = conn
        .query_row(&sql, params![assignment_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
                row.get(14)?,
                row.get(15)?,
                row.get(16)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(assignment_from_raw).transpose()
}

type LeaseRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    i64,
    String,
    i64,
    i64,
    i64,
    i64,
    Option<Vec<u8>>,
    Option<String>,
    String,
    i64,
    i64,
);

const LEASE_COLUMNS: &str = "lease_id, assignment_id, owner_node_id, writer_generation, state, acquired_ms, renewed_ms, expires_ms, revision, tenant_id, blocked_reason, operation_id, created_ms, updated_ms";

fn lease_from_raw(raw: LeaseRaw) -> Result<HostingLease, HostingError> {
    let (
        lease_id,
        assignment_id,
        owner_node_id,
        writer_generation,
        state,
        acquired_ms,
        renewed_ms,
        expires_ms,
        revision,
        tenant_id,
        blocked_reason,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let lease = HostingLease {
        lease_id: parse_id16(lease_id, "lease_id")?,
        assignment_id: parse_id16(assignment_id, "assignment_id")?,
        owner_node_id: parse_id16(owner_node_id, "owner_node_id")?,
        writer_generation: parse_u64(writer_generation, "writer_generation")?,
        state: parse_enum(HostingLeaseState::parse(&state), "lease state")?,
        acquired_ms: parse_u64(acquired_ms, "acquired_ms")?,
        renewed_ms: parse_u64(renewed_ms, "renewed_ms")?,
        expires_ms: parse_u64(expires_ms, "expires_ms")?,
        revision: parse_u64(revision, "revision")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        blocked_reason,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    lease.validate()?;
    Ok(lease)
}

fn load_lease_conn(
    conn: &Connection,
    lease_id: [u8; 16],
) -> Result<Option<HostingLease>, HostingError> {
    let sql = format!("SELECT {LEASE_COLUMNS} FROM hosting_leases WHERE lease_id=?1");
    let raw: Option<LeaseRaw> = conn
        .query_row(&sql, params![lease_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(lease_from_raw).transpose()
}

type ObjectRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    i64,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    i64,
    i64,
    Option<i64>,
    i64,
    Option<Vec<u8>>,
    String,
    i64,
    i64,
);

const OBJECT_COLUMNS: &str = "object_id, manifest_id, final_digest, size_bytes, group_id, source_domain, source_peer, assignment_id, state, retention_until_ms, replica_count, verified_at_ms, revision, tenant_id, operation_id, created_ms, updated_ms";

fn object_from_raw(raw: ObjectRaw) -> Result<HostedObject, HostingError> {
    let (
        object_id,
        manifest_id,
        final_digest,
        size_bytes,
        group_id,
        source_domain,
        source_peer,
        assignment_id,
        state,
        retention_until_ms,
        replica_count,
        verified_at_ms,
        revision,
        tenant_id,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let object = HostedObject {
        object_id: parse_id16(object_id, "object_id")?,
        manifest_id: parse_id32(manifest_id, "manifest_id")?,
        final_digest: parse_id32(final_digest, "final_digest")?,
        size_bytes: parse_u64(size_bytes, "size_bytes")?,
        group_id: parse_id16(group_id, "group_id")?,
        source_publisher: Subject::new(
            parse_id16(source_domain, "source_domain")?,
            parse_id16(source_peer, "source_peer")?,
        ),
        assignment_id: parse_id16(assignment_id, "assignment_id")?,
        state: parse_enum(HostingObjectState::parse(&state), "object state")?,
        retention_until_ms: parse_u64(retention_until_ms, "retention_until_ms")?,
        replica_count: parse_u32(replica_count, "replica_count")?,
        verified_at_ms: verified_at_ms
            .map(|value| parse_u64(value, "verified_at_ms"))
            .transpose()?,
        revision: parse_u64(revision, "revision")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    object.validate()?;
    Ok(object)
}

fn load_object_conn(
    conn: &Connection,
    object_id: [u8; 16],
) -> Result<Option<HostedObject>, HostingError> {
    let sql = format!("SELECT {OBJECT_COLUMNS} FROM hosted_objects WHERE object_id=?1");
    let raw: Option<ObjectRaw> = conn
        .query_row(&sql, params![object_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
                row.get(14)?,
                row.get(15)?,
                row.get(16)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(object_from_raw).transpose()
}

type ReplicaRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    i64,
    String,
    Option<i64>,
    i64,
    Option<Vec<u8>>,
    String,
    i64,
    i64,
);

const REPLICA_COLUMNS: &str = "replica_id, object_id, node_id, storage_ref, bytes_verified, state, verified_at_ms, revision, tenant_id, operation_id, created_ms, updated_ms";

fn replica_from_raw(raw: ReplicaRaw) -> Result<HostedReplica, HostingError> {
    let (
        replica_id,
        object_id,
        node_id,
        storage_ref,
        bytes_verified,
        state,
        verified_at_ms,
        revision,
        tenant_id,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let replica = HostedReplica {
        replica_id: parse_id16(replica_id, "replica_id")?,
        object_id: parse_id16(object_id, "object_id")?,
        node_id: parse_id16(node_id, "node_id")?,
        storage_ref,
        bytes_verified: parse_u64(bytes_verified, "bytes_verified")?,
        state: parse_enum(HostingReplicaState::parse(&state), "replica state")?,
        verified_at_ms: verified_at_ms
            .map(|value| parse_u64(value, "verified_at_ms"))
            .transpose()?,
        revision: parse_u64(revision, "revision")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    replica.validate()?;
    Ok(replica)
}

fn load_replica_conn(
    conn: &Connection,
    replica_id: [u8; 16],
) -> Result<Option<HostedReplica>, HostingError> {
    let sql = format!("SELECT {REPLICA_COLUMNS} FROM hosted_replicas WHERE replica_id=?1");
    let raw: Option<ReplicaRaw> = conn
        .query_row(&sql, params![replica_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(replica_from_raw).transpose()
}

type EventRaw = (
    i64,
    String,
    Vec<u8>,
    Vec<u8>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    String,
    Vec<u8>,
    String,
    i64,
    Option<Vec<u8>>,
    i64,
);

fn event_from_raw(raw: EventRaw) -> Result<HostingEvent, HostingError> {
    let (
        event_id,
        kind,
        actor_domain,
        actor_peer,
        service_domain,
        service_peer,
        target_kind,
        target_id,
        result_code,
        revision,
        tenant_id,
        at_ms,
    ) = raw;
    let service_subject = match (service_domain, service_peer) {
        (Some(domain), Some(peer)) => Some(Subject::new(
            parse_id16(domain, "service_domain")?,
            parse_id16(peer, "service_peer")?,
        )),
        (None, None) => None,
        _ => {
            return Err(HostingError::Storage(
                "partial service subject in hosting event".to_string(),
            ))
        }
    };
    let event = HostingEvent {
        event_id: parse_u64(event_id, "event_id")?,
        kind: parse_enum(HostingEventKind::parse(&kind), "event kind")?,
        actor: Subject::new(
            parse_id16(actor_domain, "actor_domain")?,
            parse_id16(actor_peer, "actor_peer")?,
        ),
        service_subject,
        target_kind: parse_enum(HostingTargetKind::parse(&target_kind), "target kind")?,
        target_id: parse_id16(target_id, "target_id")?,
        result_code,
        revision: parse_u64(revision, "event revision")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        at_ms: parse_u64(at_ms, "at_ms")?,
    };
    event.validate_stored()?;
    Ok(event)
}

type LedgerRaw = (
    Vec<u8>,
    String,
    Vec<u8>,
    Option<Vec<u8>>,
    i64,
    i64,
    i64,
    i64,
    i64,
);

const LEDGER_COLUMNS: &str = "ledger_id, scope_kind, scope_id, tenant_id, window_started_ms, used_bytes, revision, created_ms, updated_ms";

fn ledger_from_raw(raw: LedgerRaw) -> Result<HostingResourceLedger, HostingError> {
    let (
        ledger_id,
        scope_kind,
        scope_id,
        tenant_id,
        window_started_ms,
        used_bytes,
        revision,
        created_ms,
        updated_ms,
    ) = raw;
    let ledger = HostingResourceLedger {
        ledger_id: parse_id16(ledger_id, "ledger_id")?,
        scope: parse_enum(HostingResourceScope::parse(&scope_kind), "scope_kind")?,
        scope_id: parse_id16(scope_id, "scope_id")?,
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        window_started_ms: parse_u64(window_started_ms, "window_started_ms")?,
        used_bytes: parse_u64(used_bytes, "used_bytes")?,
        revision: parse_u64(revision, "revision")?,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    ledger.validate()?;
    Ok(ledger)
}

fn load_resource_ledger_conn(
    conn: &Connection,
    ledger_id: [u8; 16],
) -> Result<Option<HostingResourceLedger>, HostingError> {
    let sql = format!("SELECT {LEDGER_COLUMNS} FROM hosting_resource_ledger WHERE ledger_id=?1");
    let raw: Option<LedgerRaw> = conn
        .query_row(&sql, params![ledger_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(ledger_from_raw).transpose()
}

type ContributionRaw = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Option<Vec<u8>>,
    i64,
    i64,
    i64,
    String,
    i64,
    String,
    i64,
    i64,
);

const CONTRIBUTION_COLUMNS: &str = "contribution_id, object_id, assignment_id, group_id, node_id, member_domain, member_peer, tenant_id, max_bandwidth_bps, expires_at_ms, uploaded_bytes, state, revision, operation_id, created_ms, updated_ms";

fn contribution_from_raw(raw: ContributionRaw) -> Result<HostingContribution, HostingError> {
    let (
        contribution_id,
        object_id,
        assignment_id,
        group_id,
        node_id,
        member_domain,
        member_peer,
        tenant_id,
        max_bandwidth_bps,
        expires_at_ms,
        uploaded_bytes,
        state,
        revision,
        operation_id,
        created_ms,
        updated_ms,
    ) = raw;
    let contribution = HostingContribution {
        contribution_id: parse_id16(contribution_id, "contribution_id")?,
        object_id: parse_id16(object_id, "object_id")?,
        assignment_id: parse_id16(assignment_id, "assignment_id")?,
        group_id: parse_id16(group_id, "group_id")?,
        node_id: parse_id16(node_id, "node_id")?,
        member: Subject::new(
            parse_id16(member_domain, "member_domain")?,
            parse_id16(member_peer, "member_peer")?,
        ),
        tenant_id: parse_optional_id16(tenant_id, "tenant_id")?,
        max_bandwidth_bps: parse_u64(max_bandwidth_bps, "max_bandwidth_bps")?,
        expires_at_ms: parse_u64(expires_at_ms, "expires_at_ms")?,
        uploaded_bytes: parse_u64(uploaded_bytes, "uploaded_bytes")?,
        state: parse_enum(
            HostingContributionState::parse(&state),
            "contribution state",
        )?,
        revision: parse_u64(revision, "revision")?,
        operation_id,
        created_ms: parse_u64(created_ms, "created_ms")?,
        updated_ms: parse_u64(updated_ms, "updated_ms")?,
    };
    contribution.validate()?;
    Ok(contribution)
}

fn load_contribution_conn(
    conn: &Connection,
    contribution_id: [u8; 16],
) -> Result<Option<HostingContribution>, HostingError> {
    let sql = format!(
        "SELECT {CONTRIBUTION_COLUMNS} FROM hosting_contributions WHERE contribution_id=?1"
    );
    let raw: Option<ContributionRaw> = conn
        .query_row(&sql, params![contribution_id.as_slice()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
                row.get(14)?,
                row.get(15)?,
            ))
        })
        .optional()
        .map_err(storage)?;
    raw.map(contribution_from_raw).transpose()
}

type RemoteRequestRaw = (
    Vec<u8>,
    String,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    Option<i64>,
    Option<String>,
    i64,
    i64,
);

fn remote_request_from_raw(
    raw: RemoteRequestRaw,
) -> Result<HostingRemoteRequestRecord, HostingError> {
    let (
        tenant_id,
        operation_id,
        request_id,
        request_digest,
        replay_nonce,
        result_class,
        result_code,
        revision,
        state,
        created_ms,
        expires_at_ms,
    ) = raw;
    let result = HostingRemoteResultClass::parse(&result_class)
        .ok_or_else(|| HostingError::Storage("invalid remote request result class".into()))?;
    let record = HostingRemoteRequestRecord {
        tenant_id: parse_id16(tenant_id, "remote request tenant_id")?,
        operation_id,
        request_id: parse_id16(request_id, "remote request request_id")?,
        request_digest: parse_id32(request_digest, "remote request digest")?,
        replay_nonce: parse_id16(replay_nonce, "remote request nonce")?,
        result,
        result_code,
        revision: revision
            .map(|value| parse_u64(value, "remote request revision"))
            .transpose()?,
        state,
        created_ms: parse_u64(created_ms, "remote request created_ms")?,
        expires_at_ms: parse_u64(expires_at_ms, "remote request expires_at_ms")?,
    };
    record
        .validate()
        .map_err(|_| HostingError::Storage("invalid hosting remote request record".into()))?;
    Ok(record)
}

fn load_remote_request_conn(
    conn: &Connection,
    tenant_id: [u8; 16],
    operation_id: &str,
) -> Result<Option<HostingRemoteRequestRecord>, HostingError> {
    let raw: Option<RemoteRequestRaw> = conn
        .query_row(
            "SELECT tenant_id, operation_id, request_id, request_digest, replay_nonce,
                    result_class, result_code, revision, state, created_ms, expires_at_ms
             FROM hosting_remote_requests
             WHERE tenant_id=?1 AND operation_id=?2",
            params![tenant_id.as_slice(), operation_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                ))
            },
        )
        .optional()
        .map_err(storage)?;
    raw.map(remote_request_from_raw).transpose()
}

impl HostingRepository for HostingManager {
    fn save_node(&self, node: &HostNode) -> Result<(), HostingError> {
        node.validate()?;
        let node = node.clone();
        let hash = value_hash(&node)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(&tx, &node.operation_id, "node", node.node_id, &hash)? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let capabilities = serde_json::to_string(&node.capabilities).map_err(storage)?;
            if let Some(existing) = load_node_conn(&tx, node.node_id)? {
                if existing.endpoint_id != node.endpoint_id
                    || existing.service_subject != node.service_subject
                    || existing.provider_kind != node.provider_kind
                    || existing.tenant_id != node.tenant_id
                    || existing.created_ms != node.created_ms
                {
                    return Err(HostingError::Conflict("immutable node field changed"));
                }
                if node.instance_generation < existing.instance_generation {
                    return Err(HostingError::StaleGeneration {
                        expected: existing.instance_generation,
                        actual: node.instance_generation,
                    });
                }
                if node.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: node.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_nodes SET
                         endpoint_id=?1, service_domain=?2, service_peer=?3,
                         provider_kind=?4, tenant_id=?5, instance_generation=?6,
                         capabilities_json=?7, state=?8, last_seen_ms=?9, revision=?10,
                         operation_id=?11, created_ms=?12, updated_ms=?13
                     WHERE node_id=?14 AND revision=?15",
                    params![
                        node.endpoint_id.as_slice(),
                        node.service_subject.domain_id.as_slice(),
                        node.service_subject.peer_id.as_slice(),
                        node.provider_kind.as_str(),
                        node.tenant_id.map(|id| id.to_vec()),
                        node.instance_generation as i64,
                        capabilities,
                        node.state.as_str(),
                        node.last_seen_ms as i64,
                        node.revision as i64,
                        node.operation_id,
                        node.created_ms as i64,
                        node.updated_ms as i64,
                        node.node_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if node.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: node.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_nodes (
                         node_id, endpoint_id, service_domain, service_peer, provider_kind,
                         tenant_id, instance_generation, capabilities_json, state, last_seen_ms,
                         revision, operation_id, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                    params![
                        node.node_id.as_slice(),
                        node.endpoint_id.as_slice(),
                        node.service_subject.domain_id.as_slice(),
                        node.service_subject.peer_id.as_slice(),
                        node.provider_kind.as_str(),
                        node.tenant_id.map(|id| id.to_vec()),
                        node.instance_generation as i64,
                        capabilities,
                        node.state.as_str(),
                        node.last_seen_ms as i64,
                        node.revision as i64,
                        node.operation_id,
                        node.created_ms as i64,
                        node.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &node.operation_id,
                "node",
                node.node_id,
                &hash,
                node.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_node(&self, node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError> {
        self.db.read(move |conn| load_node_conn(conn, node_id))
    }

    fn list_nodes(&self, tenant: HostingTenantScope) -> Result<Vec<HostNode>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        let sql = select_sql(
            &format!("SELECT {NODE_COLUMNS} FROM hosting_nodes"),
            "node_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(node_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_grant(&self, grant: &HostingGrant) -> Result<(), HostingError> {
        grant.validate()?;
        let grant = grant.clone();
        let hash = value_hash(&grant)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(
                &tx,
                &grant.operation_id,
                "grant",
                grant.grant_id,
                &hash,
            )? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let node = load_node_conn(&tx, grant.subject_node)?.ok_or(HostingError::NotFound)?;
            if node.tenant_id != grant.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            let actions = serde_json::to_string(&grant.actions).map_err(storage)?;
            if let Some(existing) = load_grant_conn(&tx, grant.grant_id)? {
                if existing.kind != grant.kind
                    || existing.issuer != grant.issuer
                    || existing.subject_node != grant.subject_node
                    || existing.group_id != grant.group_id
                    || existing.parent_grant_id != grant.parent_grant_id
                    || existing.device_parent_grant_id != grant.device_parent_grant_id
                    || existing.tenant_id != grant.tenant_id
                    || existing.actions != grant.actions
                    || existing.storage_limit_bytes != grant.storage_limit_bytes
                    || existing.bandwidth_limit_bps != grant.bandwidth_limit_bps
                    || existing.retention_ms != grant.retention_ms
                    || existing.expires_at_ms != grant.expires_at_ms
                    || existing.device_generation != grant.device_generation
                    || existing.instance_generation != grant.instance_generation
                    || existing.created_ms != grant.created_ms
                {
                    return Err(HostingError::Conflict("immutable grant field changed"));
                }
                if grant.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: grant.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_grants SET
                         kind=?1, issuer_domain=?2, issuer_peer=?3, subject_node=?4,
                         group_id=?5, actions_json=?6, storage_limit_bytes=?7,
                         bandwidth_limit_bps=?8, retention_ms=?9, expires_at_ms=?10,
                         revision=?11, device_generation=?12, instance_generation=?13,
                         parent_grant_id=?14, device_parent_grant_id=?15, tenant_id=?16,
                         state=?17, operation_id=?18, created_ms=?19, updated_ms=?20
                     WHERE grant_id=?21 AND revision=?22",
                    params![
                        grant.kind.as_str(),
                        grant.issuer.domain_id.as_slice(),
                        grant.issuer.peer_id.as_slice(),
                        grant.subject_node.as_slice(),
                        grant.group_id.map(|id| id.to_vec()),
                        actions,
                        grant.storage_limit_bytes as i64,
                        grant.bandwidth_limit_bps as i64,
                        grant.retention_ms as i64,
                        grant.expires_at_ms as i64,
                        grant.revision as i64,
                        grant.device_generation as i64,
                        grant.instance_generation as i64,
                        grant.parent_grant_id.map(|id| id.to_vec()),
                        grant.device_parent_grant_id.map(|id| id.to_vec()),
                        grant.tenant_id.map(|id| id.to_vec()),
                        grant.state.as_str(),
                        grant.operation_id,
                        grant.created_ms as i64,
                        grant.updated_ms as i64,
                        grant.grant_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if grant.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: grant.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_grants (
                         grant_id, kind, issuer_domain, issuer_peer, subject_node, group_id,
                         actions_json, storage_limit_bytes, bandwidth_limit_bps, retention_ms,
                         expires_at_ms, revision, device_generation, instance_generation,
                         parent_grant_id, device_parent_grant_id, tenant_id, state,
                         operation_id, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
                    params![
                        grant.grant_id.as_slice(),
                        grant.kind.as_str(),
                        grant.issuer.domain_id.as_slice(),
                        grant.issuer.peer_id.as_slice(),
                        grant.subject_node.as_slice(),
                        grant.group_id.map(|id| id.to_vec()),
                        actions,
                        grant.storage_limit_bytes as i64,
                        grant.bandwidth_limit_bps as i64,
                        grant.retention_ms as i64,
                        grant.expires_at_ms as i64,
                        grant.revision as i64,
                        grant.device_generation as i64,
                        grant.instance_generation as i64,
                        grant.parent_grant_id.map(|id| id.to_vec()),
                        grant.device_parent_grant_id.map(|id| id.to_vec()),
                        grant.tenant_id.map(|id| id.to_vec()),
                        grant.state.as_str(),
                        grant.operation_id,
                        grant.created_ms as i64,
                        grant.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &grant.operation_id,
                "grant",
                grant.grant_id,
                &hash,
                grant.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_grant(&self, grant_id: [u8; 16]) -> Result<Option<HostingGrant>, HostingError> {
        self.db.read(move |conn| load_grant_conn(conn, grant_id))
    }

    fn list_grants(
        &self,
        tenant: HostingTenantScope,
        node_id: Option<[u8; 16]>,
        group_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingGrant>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter("subject_node = ?", node_id, &mut clauses, &mut values);
        push_blob_filter("group_id = ?", group_id, &mut clauses, &mut values);
        let sql = select_sql(
            &format!("SELECT {GRANT_COLUMNS} FROM hosting_grants"),
            "grant_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                        row.get(14)?,
                        row.get(15)?,
                        row.get(16)?,
                        row.get(17)?,
                        row.get(18)?,
                        row.get(19)?,
                        row.get(20)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(grant_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_assignment(&self, assignment: &HostingAssignment) -> Result<(), HostingError> {
        assignment.validate()?;
        let assignment = assignment.clone();
        let hash = value_hash(&assignment)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(
                &tx,
                &assignment.operation_id,
                "assignment",
                assignment.assignment_id,
                &hash,
            )? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let node = load_node_conn(&tx, assignment.node_id)?.ok_or(HostingError::NotFound)?;
            if node.tenant_id != assignment.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            let actions = serde_json::to_string(&assignment.actions).map_err(storage)?;
            if let Some(existing) = load_assignment_conn(&tx, assignment.assignment_id)? {
                if existing.group_id != assignment.group_id
                    || existing.node_id != assignment.node_id
                    || existing.provider_kind != assignment.provider_kind
                    || existing.tenant_id != assignment.tenant_id
                    || existing.actions != assignment.actions
                    || existing.quota_bytes != assignment.quota_bytes
                    || existing.retention_until_ms != assignment.retention_until_ms
                    || existing.created_ms != assignment.created_ms
                {
                    return Err(HostingError::Conflict("immutable assignment field changed"));
                }
                if assignment.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: assignment.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_assignments SET
                         group_id=?1, node_id=?2, provider_kind=?3, tenant_id=?4,
                         actions_json=?5, state=?6, lease_id=?7, lease_until_ms=?8,
                         writer_generation=?9, revision=?10, quota_bytes=?11, used_bytes=?12,
                         retention_until_ms=?13, operation_id=?14, created_ms=?15, updated_ms=?16
                     WHERE assignment_id=?17 AND revision=?18",
                    params![
                        assignment.group_id.as_slice(),
                        assignment.node_id.as_slice(),
                        assignment.provider_kind.as_str(),
                        assignment.tenant_id.map(|id| id.to_vec()),
                        actions,
                        assignment.state.as_str(),
                        assignment.lease_id.map(|id| id.to_vec()),
                        assignment.lease_until_ms as i64,
                        assignment.writer_generation as i64,
                        assignment.revision as i64,
                        assignment.quota_bytes as i64,
                        assignment.used_bytes as i64,
                        assignment.retention_until_ms as i64,
                        assignment.operation_id,
                        assignment.created_ms as i64,
                        assignment.updated_ms as i64,
                        assignment.assignment_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if assignment.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: assignment.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_assignments (
                         assignment_id, group_id, node_id, provider_kind, tenant_id,
                         actions_json, state, lease_id, lease_until_ms, writer_generation,
                         revision, quota_bytes, used_bytes, retention_until_ms,
                         operation_id, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                    params![
                        assignment.assignment_id.as_slice(),
                        assignment.group_id.as_slice(),
                        assignment.node_id.as_slice(),
                        assignment.provider_kind.as_str(),
                        assignment.tenant_id.map(|id| id.to_vec()),
                        actions,
                        assignment.state.as_str(),
                        assignment.lease_id.map(|id| id.to_vec()),
                        assignment.lease_until_ms as i64,
                        assignment.writer_generation as i64,
                        assignment.revision as i64,
                        assignment.quota_bytes as i64,
                        assignment.used_bytes as i64,
                        assignment.retention_until_ms as i64,
                        assignment.operation_id,
                        assignment.created_ms as i64,
                        assignment.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &assignment.operation_id,
                "assignment",
                assignment.assignment_id,
                &hash,
                assignment.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_assignment(
        &self,
        assignment_id: [u8; 16],
    ) -> Result<Option<HostingAssignment>, HostingError> {
        self.db
            .read(move |conn| load_assignment_conn(conn, assignment_id))
    }

    fn list_assignments(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        node_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingAssignment>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter("group_id = ?", group_id, &mut clauses, &mut values);
        push_blob_filter("node_id = ?", node_id, &mut clauses, &mut values);
        let sql = select_sql(
            &format!("SELECT {ASSIGNMENT_COLUMNS} FROM hosting_assignments"),
            "assignment_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                        row.get(14)?,
                        row.get(15)?,
                        row.get(16)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(assignment_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_lease(&self, lease: &HostingLease) -> Result<(), HostingError> {
        lease.validate()?;
        let lease = lease.clone();
        let hash = value_hash(&lease)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(&tx, &lease.operation_id, "lease", lease.lease_id, &hash)? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let assignment =
                load_assignment_conn(&tx, lease.assignment_id)?.ok_or(HostingError::NotFound)?;
            if assignment.tenant_id != lease.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            if let Some(existing) = load_lease_conn(&tx, lease.lease_id)? {
                if existing.assignment_id != lease.assignment_id
                    || existing.owner_node_id != lease.owner_node_id
                    || existing.writer_generation != lease.writer_generation
                    || existing.tenant_id != lease.tenant_id
                    || existing.acquired_ms != lease.acquired_ms
                    || existing.created_ms != lease.created_ms
                {
                    return Err(HostingError::Conflict("immutable lease field changed"));
                }
                if lease.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: lease.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_leases SET
                         assignment_id=?1, owner_node_id=?2, writer_generation=?3,
                         state=?4, acquired_ms=?5, renewed_ms=?6, expires_ms=?7,
                         revision=?8, tenant_id=?9, blocked_reason=?10, operation_id=?11,
                         created_ms=?12, updated_ms=?13
                     WHERE lease_id=?14 AND revision=?15",
                    params![
                        lease.assignment_id.as_slice(),
                        lease.owner_node_id.as_slice(),
                        lease.writer_generation as i64,
                        lease.state.as_str(),
                        lease.acquired_ms as i64,
                        lease.renewed_ms as i64,
                        lease.expires_ms as i64,
                        lease.revision as i64,
                        lease.tenant_id.map(|id| id.to_vec()),
                        lease.blocked_reason,
                        lease.operation_id,
                        lease.created_ms as i64,
                        lease.updated_ms as i64,
                        lease.lease_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if lease.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: lease.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_leases (
                         lease_id, assignment_id, owner_node_id, writer_generation, state,
                         acquired_ms, renewed_ms, expires_ms, revision, tenant_id,
                         blocked_reason, operation_id, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                    params![
                        lease.lease_id.as_slice(),
                        lease.assignment_id.as_slice(),
                        lease.owner_node_id.as_slice(),
                        lease.writer_generation as i64,
                        lease.state.as_str(),
                        lease.acquired_ms as i64,
                        lease.renewed_ms as i64,
                        lease.expires_ms as i64,
                        lease.revision as i64,
                        lease.tenant_id.map(|id| id.to_vec()),
                        lease.blocked_reason,
                        lease.operation_id,
                        lease.created_ms as i64,
                        lease.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &lease.operation_id,
                "lease",
                lease.lease_id,
                &hash,
                lease.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_lease(&self, lease_id: [u8; 16]) -> Result<Option<HostingLease>, HostingError> {
        self.db.read(move |conn| load_lease_conn(conn, lease_id))
    }

    fn list_leases(
        &self,
        tenant: HostingTenantScope,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingLease>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter(
            "assignment_id = ?",
            assignment_id,
            &mut clauses,
            &mut values,
        );
        let sql = select_sql(
            &format!("SELECT {LEASE_COLUMNS} FROM hosting_leases"),
            "lease_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(lease_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_object(&self, object: &HostedObject) -> Result<(), HostingError> {
        object.validate()?;
        let object = object.clone();
        let hash = value_hash(&object)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(&tx, &object.operation_id, "object", object.object_id, &hash)? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let assignment =
                load_assignment_conn(&tx, object.assignment_id)?.ok_or(HostingError::NotFound)?;
            if assignment.tenant_id != object.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            if assignment.group_id != object.group_id {
                return Err(HostingError::Conflict(
                    "object group does not match assignment",
                ));
            }
            if let Some(existing) = load_object_conn(&tx, object.object_id)? {
                if existing.manifest_id != object.manifest_id
                    || existing.final_digest != object.final_digest
                    || existing.size_bytes != object.size_bytes
                    || existing.group_id != object.group_id
                    || existing.source_publisher != object.source_publisher
                    || existing.assignment_id != object.assignment_id
                    || existing.retention_until_ms != object.retention_until_ms
                    || existing.tenant_id != object.tenant_id
                    || existing.created_ms != object.created_ms
                {
                    return Err(HostingError::Conflict("immutable object field changed"));
                }
                if object.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: object.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosted_objects SET
                         manifest_id=?1, final_digest=?2, size_bytes=?3, group_id=?4,
                         source_domain=?5, source_peer=?6, assignment_id=?7, state=?8,
                         retention_until_ms=?9, replica_count=?10, verified_at_ms=?11,
                         revision=?12, tenant_id=?13, operation_id=?14, created_ms=?15,
                         updated_ms=?16
                     WHERE object_id=?17 AND revision=?18",
                    params![
                        object.manifest_id.as_slice(),
                        object.final_digest.as_slice(),
                        object.size_bytes as i64,
                        object.group_id.as_slice(),
                        object.source_publisher.domain_id.as_slice(),
                        object.source_publisher.peer_id.as_slice(),
                        object.assignment_id.as_slice(),
                        object.state.as_str(),
                        object.retention_until_ms as i64,
                        i64::from(object.replica_count),
                        object.verified_at_ms.map(|value| value as i64),
                        object.revision as i64,
                        object.tenant_id.map(|id| id.to_vec()),
                        object.operation_id,
                        object.created_ms as i64,
                        object.updated_ms as i64,
                        object.object_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if object.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: object.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosted_objects (
                         object_id, manifest_id, final_digest, size_bytes, group_id,
                         source_domain, source_peer, assignment_id, state,
                         retention_until_ms, replica_count, verified_at_ms, revision,
                         tenant_id, operation_id, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                    params![
                        object.object_id.as_slice(),
                        object.manifest_id.as_slice(),
                        object.final_digest.as_slice(),
                        object.size_bytes as i64,
                        object.group_id.as_slice(),
                        object.source_publisher.domain_id.as_slice(),
                        object.source_publisher.peer_id.as_slice(),
                        object.assignment_id.as_slice(),
                        object.state.as_str(),
                        object.retention_until_ms as i64,
                        i64::from(object.replica_count),
                        object.verified_at_ms.map(|value| value as i64),
                        object.revision as i64,
                        object.tenant_id.map(|id| id.to_vec()),
                        object.operation_id,
                        object.created_ms as i64,
                        object.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &object.operation_id,
                "object",
                object.object_id,
                &hash,
                object.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_object(&self, object_id: [u8; 16]) -> Result<Option<HostedObject>, HostingError> {
        self.db.read(move |conn| load_object_conn(conn, object_id))
    }

    fn list_objects(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedObject>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter("group_id = ?", group_id, &mut clauses, &mut values);
        push_blob_filter(
            "assignment_id = ?",
            assignment_id,
            &mut clauses,
            &mut values,
        );
        let sql = select_sql(
            &format!("SELECT {OBJECT_COLUMNS} FROM hosted_objects"),
            "object_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                        row.get(14)?,
                        row.get(15)?,
                        row.get(16)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(object_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_replica(&self, replica: &HostedReplica) -> Result<(), HostingError> {
        replica.validate()?;
        let replica = replica.clone();
        let hash = value_hash(&replica)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(
                &tx,
                &replica.operation_id,
                "replica",
                replica.replica_id,
                &hash,
            )? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let object = load_object_conn(&tx, replica.object_id)?.ok_or(HostingError::NotFound)?;
            if object.tenant_id != replica.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            if let Some(existing) = load_replica_conn(&tx, replica.replica_id)? {
                if existing.object_id != replica.object_id
                    || existing.node_id != replica.node_id
                    || existing.storage_ref != replica.storage_ref
                    || existing.tenant_id != replica.tenant_id
                    || existing.created_ms != replica.created_ms
                {
                    return Err(HostingError::Conflict("immutable replica field changed"));
                }
                if replica.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: replica.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosted_replicas SET
                         object_id=?1, node_id=?2, storage_ref=?3, bytes_verified=?4,
                         state=?5, verified_at_ms=?6, revision=?7, tenant_id=?8,
                         operation_id=?9, created_ms=?10, updated_ms=?11
                     WHERE replica_id=?12 AND revision=?13",
                    params![
                        replica.object_id.as_slice(),
                        replica.node_id.as_slice(),
                        replica.storage_ref,
                        replica.bytes_verified as i64,
                        replica.state.as_str(),
                        replica.verified_at_ms.map(|value| value as i64),
                        replica.revision as i64,
                        replica.tenant_id.map(|id| id.to_vec()),
                        replica.operation_id,
                        replica.created_ms as i64,
                        replica.updated_ms as i64,
                        replica.replica_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if replica.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: replica.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosted_replicas (
                         replica_id, object_id, node_id, storage_ref, bytes_verified,
                         state, verified_at_ms, revision, tenant_id, operation_id,
                         created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![
                        replica.replica_id.as_slice(),
                        replica.object_id.as_slice(),
                        replica.node_id.as_slice(),
                        replica.storage_ref,
                        replica.bytes_verified as i64,
                        replica.state.as_str(),
                        replica.verified_at_ms.map(|value| value as i64),
                        replica.revision as i64,
                        replica.tenant_id.map(|id| id.to_vec()),
                        replica.operation_id,
                        replica.created_ms as i64,
                        replica.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &replica.operation_id,
                "replica",
                replica.replica_id,
                &hash,
                replica.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_replica(&self, replica_id: [u8; 16]) -> Result<Option<HostedReplica>, HostingError> {
        self.db
            .read(move |conn| load_replica_conn(conn, replica_id))
    }

    fn list_replicas(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedReplica>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter("object_id = ?", object_id, &mut clauses, &mut values);
        let sql = select_sql(
            &format!("SELECT {REPLICA_COLUMNS} FROM hosted_replicas"),
            "replica_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(replica_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn append_event(&self, event: &HostingEvent) -> Result<u64, HostingError> {
        event.validate_draft()?;
        let event = event.clone();
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            tx.execute(
                "INSERT INTO hosting_events (
                     kind, actor_domain, actor_peer, service_domain, service_peer,
                     target_kind, target_id, result_code, revision, tenant_id, at_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    event.kind.as_str(),
                    event.actor.domain_id.as_slice(),
                    event.actor.peer_id.as_slice(),
                    event.service_subject.map(|s| s.domain_id.to_vec()),
                    event.service_subject.map(|s| s.peer_id.to_vec()),
                    event.target_kind.as_str(),
                    event.target_id.as_slice(),
                    event.result_code,
                    event.revision as i64,
                    event.tenant_id.map(|id| id.to_vec()),
                    event.at_ms as i64,
                ],
            )
            .map_err(storage)?;
            let id = tx.last_insert_rowid();
            tx.commit().map_err(storage)?;
            parse_u64(id, "event_id")
        })
    }

    fn list_events(
        &self,
        tenant: HostingTenantScope,
        limit: usize,
    ) -> Result<Vec<HostingEvent>, HostingError> {
        tenant.validate()?;
        if limit == 0 || limit > asend_kernel::HOSTING_MAX_EVENT_PAGE {
            return Err(HostingError::InvalidRequest(
                "event limit must be in 1..=200",
            ));
        }
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        let base = "SELECT event_id, kind, actor_domain, actor_peer, service_domain, service_peer, target_kind, target_id, result_code, revision, tenant_id, at_ms FROM hosting_events";
        let filter = if clauses.is_empty() {
            "1=1".to_string()
        } else {
            clauses.join(" AND ")
        };
        let sql = format!("{base} WHERE {filter} ORDER BY event_id ASC LIMIT ?");
        values.push(Value::Integer(limit as i64));
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(event_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn save_contribution(&self, contribution: &HostingContribution) -> Result<(), HostingError> {
        contribution.validate()?;
        let contribution = contribution.clone();
        let hash = value_hash(&contribution)?;
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if operation_seen(
                &tx,
                &contribution.operation_id,
                "contribution",
                contribution.contribution_id,
                &hash,
            )? {
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let object =
                load_object_conn(&tx, contribution.object_id)?.ok_or(HostingError::NotFound)?;
            if object.tenant_id != contribution.tenant_id {
                return Err(HostingError::TenantMismatch);
            }
            if object.assignment_id != contribution.assignment_id
                || object.group_id != contribution.group_id
            {
                return Err(HostingError::Conflict(
                    "contribution does not match hosted object scope",
                ));
            }
            if let Some(existing) = load_contribution_conn(&tx, contribution.contribution_id)? {
                if existing.object_id != contribution.object_id
                    || existing.assignment_id != contribution.assignment_id
                    || existing.group_id != contribution.group_id
                    || existing.node_id != contribution.node_id
                    || existing.member != contribution.member
                    || existing.tenant_id != contribution.tenant_id
                    || existing.max_bandwidth_bps != contribution.max_bandwidth_bps
                    || existing.expires_at_ms != contribution.expires_at_ms
                    || existing.created_ms != contribution.created_ms
                {
                    return Err(HostingError::Conflict(
                        "immutable contribution field changed",
                    ));
                }
                if contribution.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: contribution.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_contributions SET
                         uploaded_bytes=?1, state=?2, revision=?3, operation_id=?4,
                         updated_ms=?5
                     WHERE contribution_id=?6 AND revision=?7",
                    params![
                        contribution.uploaded_bytes as i64,
                        contribution.state.as_str(),
                        contribution.revision as i64,
                        contribution.operation_id,
                        contribution.updated_ms as i64,
                        contribution.contribution_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if contribution.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: contribution.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_contributions (
                         contribution_id, object_id, assignment_id, group_id, node_id,
                         member_domain, member_peer, tenant_id, max_bandwidth_bps,
                         expires_at_ms, uploaded_bytes, state, revision, operation_id,
                         created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
                    params![
                        contribution.contribution_id.as_slice(),
                        contribution.object_id.as_slice(),
                        contribution.assignment_id.as_slice(),
                        contribution.group_id.as_slice(),
                        contribution.node_id.as_slice(),
                        contribution.member.domain_id.as_slice(),
                        contribution.member.peer_id.as_slice(),
                        contribution.tenant_id.map(|id| id.to_vec()),
                        contribution.max_bandwidth_bps as i64,
                        contribution.expires_at_ms as i64,
                        contribution.uploaded_bytes as i64,
                        contribution.state.as_str(),
                        contribution.revision as i64,
                        contribution.operation_id,
                        contribution.created_ms as i64,
                        contribution.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            record_operation(
                &tx,
                &contribution.operation_id,
                "contribution",
                contribution.contribution_id,
                &hash,
                contribution.updated_ms,
            )?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn load_contribution(
        &self,
        contribution_id: [u8; 16],
    ) -> Result<Option<HostingContribution>, HostingError> {
        self.db
            .read(move |conn| load_contribution_conn(conn, contribution_id))
    }

    fn list_contributions(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingContribution>, HostingError> {
        let mut clauses = Vec::new();
        let mut values = Vec::new();
        tenant_filter(tenant, &mut clauses, &mut values)?;
        push_blob_filter("object_id = ?", object_id, &mut clauses, &mut values);
        let sql = select_sql(
            &format!("SELECT {CONTRIBUTION_COLUMNS} FROM hosting_contributions"),
            "contribution_id ASC",
            &clauses,
        );
        self.db.read(move |conn| {
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                        row.get(14)?,
                        row.get(15)?,
                    ))
                })
                .map_err(storage)?;
            let mut items = Vec::new();
            for row in rows {
                items.push(contribution_from_raw(row.map_err(storage)?)?);
            }
            Ok(items)
        })
    }

    fn load_resource_ledger(
        &self,
        ledger_id: [u8; 16],
    ) -> Result<Option<HostingResourceLedger>, HostingError> {
        self.db
            .read(move |conn| load_resource_ledger_conn(conn, ledger_id))
    }

    fn save_resource_ledger(&self, ledger: &HostingResourceLedger) -> Result<(), HostingError> {
        ledger.validate()?;
        let ledger = ledger.clone();
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if let Some(existing) = load_resource_ledger_conn(&tx, ledger.ledger_id)? {
                if existing.scope != ledger.scope
                    || existing.scope_id != ledger.scope_id
                    || existing.tenant_id != ledger.tenant_id
                    || existing.created_ms != ledger.created_ms
                {
                    return Err(HostingError::Conflict(
                        "immutable resource ledger field changed",
                    ));
                }
                if ledger.revision != existing.revision + 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: existing.revision + 1,
                        actual: ledger.revision,
                    });
                }
                tx.execute(
                    "UPDATE hosting_resource_ledger SET
                         window_started_ms=?1, used_bytes=?2, revision=?3, updated_ms=?4
                     WHERE ledger_id=?5 AND revision=?6",
                    params![
                        ledger.window_started_ms as i64,
                        ledger.used_bytes as i64,
                        ledger.revision as i64,
                        ledger.updated_ms as i64,
                        ledger.ledger_id.as_slice(),
                        existing.revision as i64,
                    ],
                )
                .map_err(storage)?;
            } else {
                if ledger.revision != 1 {
                    return Err(HostingError::RevisionConflict {
                        expected: 1,
                        actual: ledger.revision,
                    });
                }
                tx.execute(
                    "INSERT INTO hosting_resource_ledger (
                         ledger_id, scope_kind, scope_id, tenant_id, window_started_ms,
                         used_bytes, revision, created_ms, updated_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![
                        ledger.ledger_id.as_slice(),
                        ledger.scope.as_str(),
                        ledger.scope_id.as_slice(),
                        ledger.tenant_id.map(|id| id.to_vec()),
                        ledger.window_started_ms as i64,
                        ledger.used_bytes as i64,
                        ledger.revision as i64,
                        ledger.created_ms as i64,
                        ledger.updated_ms as i64,
                    ],
                )
                .map_err(storage)?;
            }
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn save_remote_request(&self, record: &HostingRemoteRequestRecord) -> Result<(), HostingError> {
        record.validate()?;
        let record = record.clone();
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if let Some(existing) =
                load_remote_request_conn(&tx, record.tenant_id, &record.operation_id)?
            {
                existing.verify_replay(&record)?;
                tx.commit().map_err(storage)?;
                return Ok(());
            }
            let nonce_used: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM hosting_remote_requests
                     WHERE tenant_id=?1 AND replay_nonce=?2",
                    params![record.tenant_id.as_slice(), record.replay_nonce.as_slice()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage)?;
            if nonce_used.is_some() {
                return Err(HostingError::OperationConflict);
            }
            tx.execute(
                "INSERT INTO hosting_remote_requests (
                     tenant_id, operation_id, request_id, request_digest, replay_nonce,
                     result_class, result_code, revision, state, created_ms, expires_at_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    record.tenant_id.as_slice(),
                    record.operation_id,
                    record.request_id.as_slice(),
                    record.request_digest.as_slice(),
                    record.replay_nonce.as_slice(),
                    record.result.as_str(),
                    record.result_code,
                    record.revision.map(|value| value as i64),
                    record.state,
                    record.created_ms as i64,
                    record.expires_at_ms as i64,
                ],
            )
            .map_err(storage)?;
            tx.commit().map_err(storage)?;
            Ok(())
        })
    }

    fn save_remote_request_with_event(
        &self,
        record: &HostingRemoteRequestRecord,
        event: &HostingEvent,
    ) -> Result<Option<u64>, HostingError> {
        record.validate()?;
        event.validate_draft()?;
        let record = record.clone();
        let event = event.clone();
        self.db.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            if let Some(existing) =
                load_remote_request_conn(&tx, record.tenant_id, &record.operation_id)?
            {
                existing.verify_replay(&record)?;
                tx.commit().map_err(storage)?;
                return Ok(None);
            }
            let nonce_used: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM hosting_remote_requests
                     WHERE tenant_id=?1 AND replay_nonce=?2",
                    params![record.tenant_id.as_slice(), record.replay_nonce.as_slice()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage)?;
            if nonce_used.is_some() {
                return Err(HostingError::OperationConflict);
            }
            tx.execute(
                "INSERT INTO hosting_events (
                     kind, actor_domain, actor_peer, service_domain, service_peer,
                     target_kind, target_id, result_code, revision, tenant_id, at_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    event.kind.as_str(),
                    event.actor.domain_id.as_slice(),
                    event.actor.peer_id.as_slice(),
                    event.service_subject.map(|s| s.domain_id.to_vec()),
                    event.service_subject.map(|s| s.peer_id.to_vec()),
                    event.target_kind.as_str(),
                    event.target_id.as_slice(),
                    event.result_code,
                    event.revision as i64,
                    event.tenant_id.map(|id| id.to_vec()),
                    event.at_ms as i64,
                ],
            )
            .map_err(storage)?;
            let event_id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO hosting_remote_requests (
                     tenant_id, operation_id, request_id, request_digest, replay_nonce,
                     result_class, result_code, revision, state, created_ms, expires_at_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    record.tenant_id.as_slice(),
                    record.operation_id,
                    record.request_id.as_slice(),
                    record.request_digest.as_slice(),
                    record.replay_nonce.as_slice(),
                    record.result.as_str(),
                    record.result_code,
                    record.revision.map(|value| value as i64),
                    record.state,
                    record.created_ms as i64,
                    record.expires_at_ms as i64,
                ],
            )
            .map_err(storage)?;
            tx.commit().map_err(storage)?;
            parse_u64(event_id, "event_id").map(Some)
        })
    }

    fn load_remote_request(
        &self,
        tenant_id: [u8; 16],
        operation_id: &str,
    ) -> Result<Option<HostingRemoteRequestRecord>, HostingError> {
        let operation_id = operation_id.to_string();
        self.db
            .read(move |conn| load_remote_request_conn(conn, tenant_id, &operation_id))
    }
}
