# ADR-005 架构治理与可裁剪构建基线

- 日期：2026-12-25
- 状态：已采纳（ARC-01～ARC-13 收口）
- 范围：工作区 crate 边界、端口/适配器、SQLite/JSON 版本记录、构建能力矩阵、安全不变量、CI 与资源基线

## 问题

早期实现把协议、存储、网络运行时、桌面 HTTP 和状态文件集中在 `asend-core`/`asend-desktop`，旧 schema/旧 JSON/旧路由存在迁移与兼容分支，SQLite 单连接锁跨越业务等待，桌面与 CLI 重复业务状态机，且没有可重复的依赖方向/资源基线守护。需要在不保留向前兼容层的前提下，把组件边界、配置、裁剪目标、安全语义和 CI 规则固定为可验证基线。

## 候选与取舍

1. **继续单 crate + 条件模块**：改动小，但无法用真实依赖图证明协议/内核无基础设施依赖，也无法分别裁剪桌面、SQLite 或 TLS。
2. **拆分为多进程/微服务或动态插件**：违背单进程、静态装配、无外部服务约束，排除。
3. **多 crate + 按消费者小端口 + 静态组合根**：协议、内核、SQLite 适配器、入口程序分离；由入口注入具体适配器；只在有独立编译/裁剪/测试收益时拆 crate。选择该方案。

## 决定

1. **crate 边界与依赖方向**
   - `asend-protocol`：零 normal 依赖纯 codec/帧校验，不含 socket/文件系统/SQLite/TLS/运行时 I/O。
   - `asend-kernel`：纯领域类型、授权/预算/生命周期/证据、小端口、强类型配置与错误；只依赖 protocol/blake3/getrandom/serde/serde_json。
   - `asend-core`：共享应用服务、TLS 身份/配对、网络/调度/传输、JSON 仓库与文件 staging；`default = ["full"]`，`network/messaging/transfer/headless` 可裁剪。
   - `asend-store-sqlite`：唯一持有 rusqlite、schema SQL、事务、读写连接和有界单写队列；文件传输适配器随 `transfer` feature 裁剪。
   - `asend-cli`、`asend-desktop`、`asend-mobile`、`asend-bench`：各自作为 composition root；CLI 提供 `minimal/messaging/transfer/headless`，desktop/mobile 提供各自 profile。
   - 不保留旧模块路径兼容 re-export；调用方直接使用新 crate/module API。
2. **端口与适配器**
   - 按消费者拆分 `ConversationQuery`/`ConversationCommit`/`DeliveryQuery`/`DeliveryCommit`/`GroupRepository`/`MessageStoreFactory`、`TransferStore`/`TransferOperations`/`TransferFactory`、`BindingRepository`/`OperationPort`/`Clock`；`AppService` 通过构造注入端口，桌面/CLI/移动只做鉴权、解析、调用与映射。
   - 业务默认值集中在 `asend-kernel::config` 的类型化能力/运行时/桌面配置与常量；启动入口校验来源（仅 Default/CLI 受支持，拒绝 Environment/File、未知/重复/越界/非法值）。
3. **持久化与版本记录**
   - SQLite：`messages.db` 与 `files.sqlite` 使用 `PRAGMA user_version = 1` 事务化初始化；旧/未知版本显式拒绝且不改写文件，只读打开不建表；写入经有界 `SqliteWriter` 单工作线程，查询走只读 `SqliteReader`，网络/磁盘操作在事务外。
   - JSON 状态：`bindings.json` 格式版本 1（`storage_revision` 短提交）、`desktop-operations.json` 版本 1、`desktop-relay.json` 版本 2、其余桌面投影/设置文件版本 1，统一由 `PersistentJson` 原子替换并拒绝损坏/未知版本/修订冲突；旧分域操作文件与旧 `/api/snapshot` 路由显式拒绝（404/启动失败），不静默覆盖数据。
   - 协议版本：原生 `asend/1`、major/minor `1.1` 仍是候选修订（不宣称冻结/向前兼容）；ALPN `asend/1`、`asend-pair/1`、`asend-data/1`。
4. **安全能力不可裁剪**
   - 所有正式 profile 保留绑定/撤销校验与原子持久化语义；启用网络/TLS 的 messaging/transfer/headless/desktop 保留 TLS 1.3 双向证书/SPKI pin/撤销/ALPN 校验。
   - `identity.rs`、`app/bindings.rs`、`persist.rs`、`data_dir.rs`、`binding_repository.rs`、`operations.rs` 不含 `cfg(feature)` 关闭分支；禁止 insecure/skip_tls/no_verify/disable_tls/disable_revocation/disable_persistence 等 opt-out feature。
5. **CI 与架构守护**
   - `crates/asend-core/tests/architecture.rs` 使用 `cargo metadata` 与 `cargo tree` 验证真实依赖方向、feature 隔离、协议/内核纯度、适配层边界、禁用直发包装器/旧迁移标记、安全 opt-out 禁止、业务默认集中与启动能力入口。
   - `scripts/ci-check.sh` 为唯一 CI 入口（fmt/check/clippy/architecture/独立 feature check/cargo tree/全量测试/openspec），`.github/workflows/ci.yml` 记录工具链并调用它；`scripts/baseline.sh` 复现分页查询/内存、预算回收、退出排空/端口释放与大文件传输 RSS 基线。
6. **构建能力矩阵**
   - `minimal`：protocol/kernel/core 基础 + 持久化/绑定模型，无 tokio/TLS/SQLite/transfer。
   - `messaging`：+ 网络 TLS、SQLite 消息、消息/群组/relay 应用服务，无文件传输/桌面 HTTP。
   - `transfer`：+ 文件传输、发现与文件命令。
   - `headless`：+ node 守护/信号监督；CLI 默认目标。
   - `desktop`：+ 桌面 HTTP/静态资源/运行时宿主；`asend-desktop` 默认目标。
   - `mobile`：只读 SQLite 快照/应用基础，无 tokio/TLS/transfer；`asend-mobile` 默认目标。
   - 已记录独立 release 构建体积/依赖包数/冷启动/RSS 对比（见 `evidence/arc12-build-profiles-001.md`）；workspace 整体构建会合并 feature，裁剪必须独立 `-p --no-default-features --features` 验证。

## 验证结果

- ARC-01～ARC-12 证据：`evidence/arc01-baseline-001.md`～`evidence/arc12-build-profiles-001.md`。
- 全量验证：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --locked --offline`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --no-fail-fast`、`openspec validate --all --strict`。
- 自动化守护：`cargo test -p asend-core --test architecture --locked --offline`（真实依赖图、feature 裁剪、边界与清理守卫）。
- 资源基线：`scripts/baseline.sh`（pagination query=3/page + RSS、预算归零、HTTP 退出/端口释放、16MiB 大文件传输 RSS/延迟）。

## 影响与限制

- 旧数据格式不迁移：操作者需在升级前备份/重置；损坏/旧版本显式拒绝。
- 仅单机 Linux 做自动化与基线；Windows/macOS、非 root、真实断电/ENOSPC/EIO、Android/iOS、真实浏览器/Tauri、双机/弱网/独立实现与长时高并发基准为 NOT_RUN。
- Android/iOS 宿主仍只验证最小只读入口，未接入真实系统壳。

## 可逆退出

- 回退构建治理：移除各 crate feature/optional 依赖与 cfg 门控，恢复 ARC-12 前的默认依赖与入口；删除 `docs/architecture.md`、本 ADR、`scripts/ci-check.sh`、`scripts/baseline.sh`、`.github/workflows/ci.yml` 与 ARC-13 测试。
- 回退 crate 拆分：按 ARC-10/11 证据把 `asend-store-sqlite`/`asend-protocol`/`asend-kernel` 源码迁回 `asend-core` 并恢复旧模块导入（数据格式与 schema 不变；回退前保留数据目录一致性备份）。
- 回退 SQLite schema：schema `user_version=1` 与 ARC-01 前旧库不兼容；需从备份恢复，禁止静默改写旧库。
