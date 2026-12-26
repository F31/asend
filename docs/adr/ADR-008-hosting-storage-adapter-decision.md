# ADR-008 托管存储适配器严格撤销决策（ND39）

- 日期：2026-12-26
- 状态：已采纳（HOST-13 / ND39 适配器决策；当前仅本地受控存储实现）
- 范围：`HostingContentStore` 适配器能力声明、严格撤销候选筛选、外部对象存储/CDN 不满足硬条件时的拒绝边界；对应 `reference/v0.10.1/docs/asend_D04_开放接口与扩展开发规范_V0.10.1.md` D04-45 与 `cases101.csv` ND39
- 关联：`ADR-006-hosting-grant-boundaries.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md`

## 问题

D04-45 要求外部对象存储/CDN 适配器必须声明所能执行的访问控制、撤销传播、缓存期限、地域与明文可见性；不满足硬条件时不得选择。若适配器无法阻断后续读取，不能承接严格撤回型共享；只凭外部对象地址不授予永久下载权；外部存储成功不等于原生终端 `SAVED`。

ND39 的刺激是“外部存储不支持严格撤销”，预期行为是“不选入严格候选”，证据为适配器决策。当前产品只有本地受控 `FileHostingContentStore`，没有外部存储适配器；不能用一个仅写文档的“以后支持”声明替代可执行的候选筛选，也不能因为本地可用就默认接纳不满足条件的外部存储。

## 决定

1. **纯领域能力声明**
   - `HostingStorageCapabilities` 必须声明：
     - `external_object_storage`（是否外部对象存储）；
     - `access_control`（`PerRequestAuthorization` / `OpaqueCapabilityUrl` / `Public`）；
     - `revocation_propagation`（`Immediate` / `Bounded` / `None`）；
     - `max_cache_ttl_ms`；
     - `region`（公开地域标识，非空且无控制字符）；
     - `plaintext_visibility`（`HostOnly` / `ProviderVisible` / `Public`）。
   - 以上字段为 adapter 声明而非口头承诺；缺失/非法声明视为 `HOSTING_STORAGE_CAPABILITIES_INVALID`。

2. **严格撤销硬条件**
   - `HostingStorageRequirement::StrictRevocation` 要求同时满足：
     - 逐请求授权（`PerRequestAuthorization`），拒绝 `OpaqueCapabilityUrl` / `Public`（`HOSTING_STORAGE_ACCESS_CONTROL_UNPROVEN`）；
     - 撤销传播 `Immediate`，拒绝 `Bounded` / `None`（`HOSTING_STORAGE_REVOCATION_UNPROVEN`）；
     - 允许共享缓存期限为 `0`，拒绝任何 `max_cache_ttl_ms > 0`（`HOSTING_STORAGE_CACHE_TTL_UNBOUNDED`）；
     - 明确非空地域声明（`HOSTING_STORAGE_REGION_UNSPECIFIED`）；
     - 仅宿主可见明文（`HostOnly`），拒绝 `ProviderVisible` / `Public`（`HOSTING_STORAGE_PLAINTEXT_EXPOSED`）。
   - 外部存储不支持严格撤销时**不选入严格候选**；候选筛选记录每个候选的 `eligible`/拒绝原因，未选中的候选不参与分发。
   - 若没有任何合格候选，返回 `selected = None` 且不自动降级、不扩大权限、不自动切换到其他候选。

3. **当前实现选择**
   - 当前阶段仅选择本机受控 `FileHostingContentStore`：`external_object_storage = false`，读写经 `AppService` 逐请求授权与对象状态门控，缓存期限为 `0`，地域声明 `local-controlled`，明文仅宿主可见，声明撤销传播为 `Immediate`（读取路径在读取本地字节前拒绝已撤销/过期对象）。
   - 本轮不选择任何外部对象存储或 CDN 适配器；HOST-17 起由 ADR-010 增加本地 `FileHostingContentStore` 受控 `hosting-objects` 字节擦除（失败或存储不合格时仍保留 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED` 义务），清理仍保持 `complete=false` 与 `USER_LOCAL_COPIES_NOT_VERIFIED`，不声称删除用户本地/其他设备副本。
   - `AppService` 在 `prepare_hosting_object` / `copy_hosting_object_replica` / `publish_hosting_object` / `retrieve_hosting_object` / `import_hosting_file` 前复核注入存储的严格撤销资格；不满足时返回对应 `HOSTING_STORAGE_*` 拒绝码，不写对象、不写副本、不读取外部存储。撤销、清理与只读查询不因存储失去资格而被阻断。
   - 只凭外部对象地址不授予永久下载权；仅预览时只给授权派生内容；外部存储成功不等于原生终端 `SAVED`；取件仍返回 `member_saved=false`、`SAVED` 屏障独立。

## 影响

- 正面：ND39 从文档决策变为可执行、可测试、可审计的候选筛选；不合格外部存储无法通过“先接上再说”绕过严格撤销硬条件；本地与未来外部适配器共用同一能力声明与拒绝原因。
- 成本：未来接入外部存储前必须实现真实访问控制、立即撤销传播/缓存清理、地域与明文可见性证明，并通过独立契约、故障与安全评审；不能只增加一个 URL 适配器。
- 兼容：不修改原生 r2 协议，不新增外部 crate，不改既有 `messages.db`/`files.sqlite` schema，不改变当前本地存储数据路径与 `hosting.sqlite` 表结构。

## 验证结果

- HOST-13 先写失败测试：`asend-kernel/tests/hosting_storage_decision.rs` 2 项（硬条件逐项拒绝/外部无严格撤销不选中/无合格候选不扩容/非法标签）、`asend-core/tests/hosting_storage_adapter.rs` 1 项（注入不支持严格撤销的外部存储：写入/取件均拒绝且不触发存储读写、无对象创建；本地存储仍合格且可发布/取件）。
- 实现后定向测试、架构守卫、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./scripts/ci-check.sh`、`openspec validate --all --strict`、`git diff --check` 通过情况见 `evidence/HOST-13.md`。
- 真实外部对象存储/CDN、云端撤销传播、跨地域/租户真实部署与外部存储与 SAVED 的实机验证均为 `NOT_RUN`。

## 可逆退出

删除 `docs/adr/ADR-008-hosting-storage-adapter-decision.md` 与 `evidence/HOST-13*`，移除 kernel 能力声明/筛选类型与 `HostingContentStore::capabilities`、还原 `FileHostingContentStore` 与 core 存储资格复核、architecture 守卫、HOST-12 之后的任务/计划/WORK 记录；不触碰既有数据库与 `evidence/UI-GUIDE-01/`。若未来收缩决策，仅关闭外部存储准入入口并保留审计与只读状态，不静默接纳不满足严格撤销的候选。
