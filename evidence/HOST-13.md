# HOST-13 存储适配器严格撤销决策（ND39 本地决策）

2026-12-26，任务 **HOST-13**（HOST-12 后的本地补齐卡；补齐 ND39 外部存储不支持严格撤销时的适配器决策）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel / core / ADR / architecture 测试改动；未提交、未推送。

## 1. 目标与边界

按 D04-45、`cases101.csv` ND39 与 ADR-006 补齐本地决策：

1. **可执行的能力声明**：托管存储适配器必须声明访问控制、撤销传播、最大缓存期限、地域与明文可见性，以及是否为外部对象存储。
2. **严格撤销硬条件**：`StrictRevocation` 要求逐请求授权、`Immediate` 撤销传播、`max_cache_ttl_ms=0`、明确地域、`HostOnly` 明文；任一项不满足必须拒绝。
3. **ND39 刺激**：外部存储不支持严格撤销（如 `revocation_propagation=None` / `Bounded`、opaque URL、共享缓存、provider/public 明文或缺失地域）→ **不选入严格候选**；无合格候选返回 `selected=None`，不自动降级/扩容到弱适配器。
4. **读写边界执行**：注入不满足严格撤销条件的存储时，prepare/copy/publish/retrieve/import 前明确拒绝，不写对象/不读外部存储；撤销、清理与只读查询不被阻断；本地受控存储继续满足准入。
5. **边界**：当前不接任何外部对象存储/CDN，不声称本地清理物理擦除，不声称外部存储成功等于 `SAVED`；真实外部存储/跨地域撤销传播等保持 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-kernel/tests/hosting_storage_decision.rs`（2 项：硬条件逐项拒绝；外部无严格撤销不选中/本地候选可选/无合格候选不扩容/非法标签）与 `crates/asend-core/tests/hosting_storage_adapter.rs`（1 项：注入外部存储写入与读取均拒绝且不触发底层读写、无对象创建；本地存储仍可发布/读取）。
- 实现前 kernel/core 均退出 **101**（缺 `HostingStorage*` 类型/函数与 `HostingContentStore::capabilities`/`hosting_storage_adapter_decision`，`evidence/HOST-13/red-kernel-storage-decision.log`、`evidence/HOST-13/red-core-storage-adapter.log`）。
- 实现后修正测试夹具一处字段访问错误（`local.clone()` 改为 `local.capabilities.clone()`），无产品测试跳过或伪造。

### 实现

`crates/asend-kernel/src/hosting.rs`：

- 新增 `HostingStorageAccessControl`（`PerRequestAuthorization`/`OpaqueCapabilityUrl`/`Public`）、`HostingStorageRevocationPropagation`（`Immediate`/`Bounded`/`None`）、`HostingStoragePlaintextVisibility`（`HostOnly`/`ProviderVisible`/`Public`）、`HostingStorageCapabilities`（含 `external_object_storage`/`max_cache_ttl_ms`/`region`）。
- 新增 `HostingStorageRequirement::StrictRevocation`、`HostingStorageDecisionDenial`（`InvalidCapabilities`/`AccessControlUnproven`/`RevocationUnproven`/`CacheTtlUnbounded`/`RegionUnspecified`/`PlaintextExposed`）及固定原因码 `HOSTING_STORAGE_*`。
- 新增 `evaluate_hosting_storage_candidate` 纯硬条件检查与 `select_hosting_storage_candidate`（记录每个候选 `eligible`/`denial`，只选首个合格候选；无合格候选 `selected=None`，不降级）。
- `HostingContentStore` 增加 `capabilities()` 端口方法。

`crates/asend-core/src/hosting_content.rs`：

- `FileHostingContentStore::capabilities()` 声明本地受控存储：非外部、逐请求授权（由 AppService 读路径门控）、`Immediate` 撤销读取、零缓存、地域 `local-controlled`、`HostOnly` 明文；仍诚实在清理时标注物理擦除未执行。

`crates/asend-core/src/app/hosting.rs`：

- 新增 `hosting_storage_adapter_decision()`（返回 `Result<(), HostingStorageDecisionDenial>`）与 `ensure_hosting_storage_adapter_eligible()`（映射为对应 `HOSTING_STORAGE_*` 错误码）。
- `prepare_hosting_object` / `copy_hosting_object_replica` / `publish_hosting_object` / `retrieve_hosting_object` / `import_hosting_file` 在授权后、写入/读取存储前复核存储资格；不满足则拒绝且不创建对象、不调用外部存储读写。撤销/清理路径不检查此资格。

`docs/adr/ADR-008-hosting-storage-adapter-decision.md`：

- 记录 ND39 决策：硬条件、当前仅本地 `FileHostingContentStore` 被选择、不接外部存储/CDN、不自动降级、不把外部对象地址当永久下载权、外部存储成功不等于 `SAVED`、物理擦除仍诚实部分、未来外部适配器须另行契约/故障/安全评审。

`crates/asend-core/tests/architecture.rs`：

- 守卫补充存储能力类型/拒绝原因/候选函数、本地 `capabilities()` 声明与 ADR-008 关键边界、core 至少 5 处读写资格复核。

## 3. 验证结果

- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-13/fmt.log`）。
- `cargo test -p asend-kernel --test hosting_storage_decision --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-13/kernel-storage-decision.log`）：
  - 本地声明通过；opaque/public 访问控制、`Bounded`/`None` 撤销传播、非零缓存、空/控制字符地域、provider/public 明文分别以对应拒绝码拒绝；
  - 外部无严格撤销候选 `eligible=false` 且 `denial=RevocationUnproven`，有本地候选时仅选本地；仅外部候选时 `selected=None` 不降级；非法 adapter label 拒绝。
- `cargo test -p asend-kernel --locked --offline`：退出 **0**（`evidence/HOST-13/reg-kernel.log`，含 `hosting_domain` 4 项与 storage decision 2 项等全部通过）。
- `cargo test -p asend-core --test hosting_storage_adapter --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-13/core-storage-adapter.log`）：注入不支持严格撤销的外部存储后 `hosting_storage_adapter_decision` 返回 `RevocationUnproven`；import 返回 `HOSTING_STORAGE_REVOCATION_UNPROVEN`，对象列表为空、外部存储读写计数均 0；本地存储仍通过决策并能真实发布对象；再用不合格外部存储打开并取件时同样拒绝且不触发外部读。
- 回归：`hosting_content` **5 passed**；`architecture` **26 passed**（`evidence/HOST-13/core-targeted.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-13/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-13/ci-check.log`，`evidence/HOST-13/ci-check.exit`）；**102 个测试结果合计 363 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-13/openspec.log`）。
- `git diff --check`：退出 **0**（`evidence/HOST-13/diff-check.log`）。

## 4. ND 状态更新

- ND39：由 `NOT_RUN` 更新为 **PASS（本地适配器决策）**——外部存储不支持严格撤销时被判为不合格且不选入严格候选，无合格候选不自动降级/扩容；当前仅选择本地受控存储并在本地写入/读取边界执行复核。
- ND42 已为本地持久化资源账本/限速模型 PASS（见 `evidence/HOST-12.md`）；ND45/ND46/ND47 与附件25 实机故障/容量演练保持 `NOT_RUN`。

## 5. 未测项（NOT_RUN）

- 真实外部对象存储/CDN 适配器、云端访问控制/撤销传播/缓存清空/地域与明文可见性的实机验证；
- 外部存储成功与原生终端 `SAVED` 的独立屏障联动；当前仍只返回 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`；
- 真实双机、真实断电/满盘/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- ND45 跨机源离线取件与真实 SAVED 屏障、ND46/47 files101 完整场景；
- 远程平台控制面仍 `DRAFT_NOT_FROZEN`/`NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-kernel/tests/hosting_storage_decision.rs`
- `crates/asend-core/tests/hosting_storage_adapter.rs`
- `docs/adr/ADR-008-hosting-storage-adapter-decision.md`
- `evidence/HOST-13/`、`evidence/HOST-13.md`

还原：

- `crates/asend-kernel/src/hosting.rs` 存储能力声明/筛选类型/端口 `capabilities()`
- `crates/asend-core/src/hosting_content.rs` 本地能力声明
- `crates/asend-core/src/app/hosting.rs` 资格复核方法与 5 处调用
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

不修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

继续推进本地可验证残余缺口（ND45/46/47 files101 场景边界）；真实双机/故障/容量演练与附件25/3.1 评审待环境具备后执行。不自动提交、不推送。
