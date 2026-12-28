# HOST-45 外部对象存储/CDN 适配器准入评审门禁（ND39）

2026-12-27，任务 **HOST-45**（按 HOST-38 Phase 6；在 ADR-008 严格撤销硬条件之上补齐外部存储依赖/许可证/平台/体积评审字段、显式 opt-in 默认关闭与运行期准入拒绝；不选择外部产品、不新增外部依赖、不改 r2/X101/既有数据库 schema）。基线 `3140687`（工作区含 HOST-19～HOST-44 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 沿用 ADR-008：逐请求授权、`Immediate` 撤销传播、`max_cache_ttl_ms=0`、明确地域、`HostOnly` 明文；不满足不选入严格候选、无合格候选不自动降级/扩容；
- HOST-45 新增：外部存储适配器必须显式声明 `adapter_label`/`dependency`/`license`/`platforms`/`binary_size_impact_bytes` 评审字段；缺失或非法返回 `HOSTING_STORAGE_REVIEW_UNPROVEN`；
- 默认关闭：`AppService` 外部存储开关默认 `false`、评审默认 `None`，仅显式 builder 方法可设置；默认策略下外部适配器写读前返回 `HOSTING_EXTERNAL_STORAGE_DISABLED` 且不触达适配器；
- 显式 opt-in 但无/不完整评审仍拒绝 `HOSTING_STORAGE_REVIEW_UNPROVEN`；严格撤销硬条件优先检查并返回既有 `HOSTING_STORAGE_*` 拒绝码；
- 本地受控 `FileHostingContentStore` 不受外部开关/评审影响；不新增环境变量/配置文件/CLI 默认启用路径；
- **诚实边界**：本轮未选择任何外部对象存储/CDN 产品、未评估具体供应商、未新增依赖/不改许可证/支持平台/包体；core 测试使用注入的内存严格合规适配器仅验证本地准入门禁，真实外部撤销传播/缓存期限/地域/部署证据仍 `NOT_RUN`；外部存储成功不等于 `SAVED`。

## 2. 红灯（test-first）

- 新增 `crates/asend-kernel/tests/hosting_external_storage_review.rs` 2 项与 `crates/asend-core/tests/hosting_external_storage_gate.rs` 1 项；实现前缺 `HostingExternalStorageReview`/`evaluate_hosting_external_storage_candidate`/新增拒绝变体/`AppService` 默认关闭 builder，编译失败退出 **101**（`evidence/HOST-45/red-kernel-review.log`、`red-core-gate.log`）。

## 3. 最小实现

- kernel `crates/asend-kernel/src/hosting.rs`：
  - 新增 `HostingExternalStorageReview` 与 `validate()`（非空/长度/控制字符、1..=16 平台、体积影响 >0）；
  - `HostingStorageDecisionDenial` 新增 `ExternalStorageDisabled`（`HOSTING_EXTERNAL_STORAGE_DISABLED`）与 `ExternalReviewUnproven`（`HOSTING_STORAGE_REVIEW_UNPROVEN`）；
  - 新增 `evaluate_hosting_external_storage_candidate(capabilities, requirement, review, explicitly_enabled)`：先执行严格撤销硬条件；本地存储直接通过；外部存储要求显式 opt-in 且评审完整；
- core `crates/asend-core/src/app/mod.rs`：`AppService` 新增默认关闭字段 `hosting_external_storage_enabled=false`、`hosting_external_storage_review=None` 与显式 builder `with_hosting_external_storage_enabled`/`with_hosting_external_storage_review`；两套组装路径默认值一致；
- core `crates/asend-core/src/app/hosting.rs`：`hosting_storage_adapter_decision()` 改调外部存储准入函数，写/读前既有 `ensure_hosting_storage_adapter_eligible()` 复核自动覆盖新拒绝码；
- 新增 `docs/adr/ADR-012-hosting-external-storage-review-gate.md`：记录问题、候选与依赖/许可证/平台/体积评审（无产品选中、零新增依赖/包体）、决定、验证、体积/运行影响与可逆退出；`cross-machine-contract-review.md` 追加 HOST-45 AI 角色评审记录与保留风险；
- architecture 新增 `hosting_external_storage_review_gate_is_default_off_and_adds_no_dependency` 守卫（ADR/领域/默认字段/显式 builder/core 调用/无外部 SDK 依赖/测试原因码），并更新既有 core app 守卫指向新包装函数。

## 4. 测试与验证结果

- `hosting_external_storage_review` **2 passed**（`evidence/HOST-45/green-kernel-review.log`）：严格合规外部默认关闭、显式开启无评审/七类非法评审拒绝、显式开启+完整评审通过、本地存储默认通过、严格撤销优先返回 `RevocationUnproven`；
- `hosting_external_storage_gate` **1 passed**（`evidence/HOST-45/green-core-gate.log`）：默认关闭写前拒绝且外部写/读/对象计数为 0；无评审/空依赖拒绝；开启+完整评审可真实经注入适配器写入/读取且 `member_saved=false`；重新以默认关闭打开后读取既有对象在触达适配器前拒绝且读计数不增；
- HOST-13 回归：`hosting_storage_decision` **2 passed**、`hosting_storage_adapter` **1 passed**（`kernel-storage-regression.log`、`core-storage-regression.log`）；
- architecture **38 passed**（`evidence/HOST-45/architecture.log`）；
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）；`openspec validate --all --strict` 127 passed（`openspec.log`）；`git diff --check` 退出 0（`diff-check.log`）；
- 全量 `./scripts/ci-check.sh`：退出 **0**；121 个 test result 全部 ok，**435 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-45/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 真实外部对象存储/CDN 适配器、真实依赖/许可证/平台/体积实测、云端访问控制/撤销传播/缓存清空/跨地域证据、真实外部存储与 `SAVED` 独立屏障联动、真实双机/断电/弱网/独立安全审计仍 `NOT_RUN`；
- HOST-46 平台远程写/强制接管/租约回收独立审批仍 `NOT_RUN` 且保持拒绝/`NOT_FROZEN`；真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；整体契约仍 `PROPOSED_NOT_FROZEN` / `DRAFT_NOT_FROZEN`。

## 6. 回退方式

- 删除 `docs/adr/ADR-012-hosting-external-storage-review-gate.md`、`evidence/HOST-45.md`、`evidence/HOST-45/`、`crates/asend-kernel/tests/hosting_external_storage_review.rs`、`crates/asend-core/tests/hosting_external_storage_gate.rs` 与 `WORK.md`/计划/评审记录中的 HOST-45 增补；
- 还原 kernel 评审类型/函数/拒绝变体、core `AppService` 默认字段与 builder、`hosting_storage_adapter_decision` 调用、architecture 新增守卫及既有守卫函数名更新；
- 不修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。
