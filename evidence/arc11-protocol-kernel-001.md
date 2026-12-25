# arc11-protocol-kernel-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-11 纯协议与最小内核边界。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 先写失败测试与首次失败

在 `crates/asend-core/tests/architecture.rs` 先加入 2 项边界/依赖行为测试并运行，初跑 **2 failed / 13 passed**（退出码 101）：

- `protocol_crate_is_pure_zero_dependency_codec_boundary`：失败原因 `missing asend-protocol crate`（协议仍内嵌在 core，无法独立验证零依赖与无 I/O）。
- `kernel_crate_owns_domain_ports_errors_without_infrastructure_adapters`：失败原因 `missing asend-kernel crate`（领域/端口/错误仍与网络/TLS/存储适配器及 core 耦合）。

实现后两项通过；同时保留/强化已有依赖方向检查（core 正常依赖无 rusqlite/适配器，增加 core→protocol/kernel、adapter→protocol/kernel 断言；kernel 依赖白名单检查）。

## 实现变更

- 11.1 纯协议边界：
  - 新增 workspace crate `crates/asend-protocol`（`Cargo.toml` 无 normal dependencies），迁入原 `crates/asend-core/src/protocol/mod.rs` 全部帧编解码、字段校验、消息结构、编码/解码与逻辑通道函数。
  - 删除 core `protocol` 模块与目录，core 及所有调用方（CLI/desktop/mobile/bench/store-sqlite/测试）直接改用 `asend_protocol`，不保留 re-export 兼容模块。
  - 原 `crates/asend-core/tests/{wire_codec,contract_vectors}.rs` 迁至 `crates/asend-protocol/tests/`，独立运行 11 项协议测试；协议 crate normal 依赖仍为零（仅 dev-deps serde/serde_json）。
  - 架构扫描确认协议 crate 源码无 `std::net`/`std::fs`/`std::sync`/`std::thread`/`tokio`/`rusqlite`/`rustls`/socket 类型。

- 11.2 最小内核/领域边界：
  - 新增 workspace crate `crates/asend-kernel`，仅依赖 `asend-protocol`、`blake3`、`getrandom`、`serde`、`serde_json`，严格无 tokio/rustls/tokio-rustls/rcgen/x509-parser/sha2/time/rusqlite/core/adapter 依赖。
  - 迁入 kernel（root 统一导出，无基础设施 I/O）：
    - 主体/端点：`Subject`、`DeliveryState`/投递/会话/群组领域类型、`StorageError`、`EndpointIdentity` 纯数据（cert/key/endpoint_id + `from_parts`）、`IdentityError`、`ValidatedCertificate`、`PAIR_ALPN`/`BUSINESS_ALPN`/`DATA_ALPN`。
    - 授权：`BindingStore`/`BindingState`/`BindingEntry`/`BindingSnapshot`/`PairCode`/`PairingWindow`/`PairingSession`/`PairingOutcome`/`PairingError`（纯状态机，仅注入时间/nonce，不持有网络流）。
    - 预算/生命周期：`LoadControl`/`NodeBudget`/`BudgetGuard`/`BudgetKind`/`BudgetSnapshot`/`CongestionController`/`CongestionLevel`/`RevocationGate`/`ShutdownController`/`ShutdownReport`/`Lifecycle`/`Direction`/`ConnectionPermit`/`DiskJobPermit`/`LoadError`、`CreditWindow`/`CreditError`/`CreditUpdate`。
    - 证据/操作：`OperationState`/`OperationRecord`/`OperationStore`/`NewOperation`/`BeginOutcome`/`OperationError`/`OperationMutation`/`OperationPort`/`OPERATIONS_FORMAT_VERSION`、`PersistError`、`FileError`/`FileManifest`/`ManifestEntry`/`TransferState`/`TransferKey`/`TransferSummary`/`FileEvent`/`CommitEcho`/`ResumeInfo`/`TransferStatus`/`parse_resource_reference` 等文件领域与证据类型。
    - 小端口：`ConversationQuery`/`ConversationCommit`/`DeliveryQuery`/`DeliveryCommit`/`GroupRepository`/`MessageStore`/`MessageStoreFactory`（含 Arc 转发）、`TransferStore`/`TransferOperations`/`TransferFactory`、`BindingRepository`/`OperationPort`/`Clock`/`SystemClock`。
    - 纯配置常量：`config.rs` 全部常量（schema 版本、数据文件名、限制、默认超时等）移入 kernel `asend_kernel::config`。
  - TLS/证书与网络适配留在 core：
    - `crates/asend-core/src/identity.rs` 仅保留 rcgen 生成、x509 解析/签名校验/SPKI、rustls TLS1.3 配置、`load_or_generate_in_dir`/`load_identity_from_dir`/`save_identity_to_dir`/`generate_identity_at`/`validate_certificate`/`pairing_client_config`/`pairing_server_config` 等适配器函数。
    - `crates/asend-core/src/pairing.rs` 仅保留 `PairingChannel`、`connect_pairing`/`accept_pairing`、TLS 流读写与截止时间等待。
    - JSON/文件适配留在 core：`persist.rs`（`PersistentJson`/`atomic_write`/`LoadedJson`）、`binding_repository.rs`（`JsonBindingRepository` 实现 kernel `BindingRepository`）、`operations.rs`（`OperationRepository` 实现 kernel `OperationPort`）、`data_dir.rs`、`files/disk.rs`（staging/publish/digest 文件操作）、`hashing.rs`、`app/*`、网络 `business/data/transfer/group/node/runtime/scheduler` 等。
  - core 删除原 `src/{protocol,storage,load,credit,config}` 模块与 `files/domain.rs`，所有调用方（core/CLI/desktop/mobile/bench/store-sqlite/测试）直接更新为 `asend_protocol`/`asend_kernel` 导入；未保留任何兼容 re-export。
  - 新增 `crates/asend-kernel/tests/domain_kernel.rs` 3 项独立纯域测试：Subject/manifest 校验、BindingStore/LoadControl 生命周期无传输运行、OperationRecord 证据字段严格反序列化。
  - 架构扫描确认 kernel 源码无 `std::fs`/`std::net`/tokio/rustls/x509/rcgen/rusqlite/socket/SQLite/PRAGMA/CREATE TABLE 等基础设施记号；core `identity.rs` 仍持有 rustls/x509/rcgen。

- 11.3 crate 拆分与调用方迁移：
  - workspace 新增 `asend-protocol`、`asend-kernel` 成员；`asend-core`、`asend-store-sqlite`、`asend-cli`、`asend-desktop`、`asend-mobile`、`asend-bench` 直接依赖对应 crate。`Cargo.lock` 更新（无新增外部 registry crate，仅 workspace 成员与协议 crate 测试使用已锁定的 serde/serde_json dev-deps）。

- 11.4 依赖树与最小构建验证：
  - `cargo tree -p asend-protocol --edges normal` → 仅 `asend-protocol` 自身（0 normal deps）。
  - `cargo tree -p asend-kernel --edges normal` → `asend-kernel` 直接依赖 `asend-protocol`、`blake3`、`getrandom`、`serde`、`serde_json`，无 tokio/rustls/x509/rcgen/sha2/time/rusqlite。
  - `cargo tree -p asend-core --edges normal --depth 1` → 含 `asend-kernel`、`asend-protocol`，无 rusqlite/适配器。
  - `cargo build -p asend-protocol -p asend-kernel --locked --offline` 退出 0（最小独立构建）。
  - 架构测试新增/更新：`protocol_crate_is_pure_zero_dependency_codec_boundary`、`kernel_crate_owns_domain_ports_errors_without_infrastructure_adapters`、依赖方向断言、端口声明/实现守卫；旧路径测试更新到 kernel 源文件。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 74 个 test result 全通过，合计 269 passed，0 failed |
| `cargo test -p asend-protocol -p asend-kernel --locked --offline` | 0 | 协议 11 项 + kernel 3 项独立通过 |
| `cargo build -p asend-protocol -p asend-kernel --locked --offline` | 0 | 最小独立构建通过 |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

## 未测项（NOT_RUN）

- Windows/macOS 实机桌面/CLI/移动适配器、TLS 证书宿主/文件权限/信号/句柄清理复验。
- 非 root 权限、真实掉电/强制终止、ENOSPC/EIO 注入恢复。
- 真实 Android/iOS 宿主、真实浏览器/Tauri 宿主安全复验。
- 真实双机/弱网、独立实现互通、高并发长稳/内存与性能基准。
- 不同 feature/目标独立裁剪矩阵与二进制体积/RSS 对比（ARC-12 继续验证）。

## 回退与下一步

- 回退：将 `asend-protocol` 源码迁回 core `src/protocol/`，将 `asend-kernel` 各模块迁回 core 原 `storage/`、`load.rs`、`credit.rs`、`config.rs`、`files/domain.rs`、`identity.rs`/`pairing.rs`/`operations.rs`/`persist.rs`/`binding_repository.rs`/`app/mod.rs` 定义，恢复 core 模块声明与 re-export 及全部 `asend_core::...` 导入，迁回两个协议测试，删除新 crate 与 kernel 独立测试并回退 `Cargo.toml`/`Cargo.lock`。数据格式/schema 未变化，回退无需数据迁移，回退前保留数据目录一致性备份。
- 下一步：按顺序推进 **ARC-12：构建能力裁剪与配置化**。
