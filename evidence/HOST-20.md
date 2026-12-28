# HOST-20 平台运营公开对象/协传摘要与服务主体 files101 边界

2026-12-27，任务 **HOST-20**（补齐 HOST-12～HOST-19 新增对象/协传能力在平台只读运营、租户隔离与平台服务主体边界上的收口；同时推进 HOST 2.3 负向/权限/撤权边界验证）。基线 `3140687`；此卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 目标与边界

1. **平台只读运营快照**：`HostingPlatformOpsSnapshot` 新增租户内公开对象摘要 `objects` 与成员协传摘要 `contributions`（仅公开 ID、状态、大小/保留期/带宽/到期/已上传字节/修订等），不包含内容正文、源路径、内部 `storage_ref`、操作 ID 或密钥；`hosting_platform_ops_snapshot` 按 `tenant_id` 过滤，不返回其他租户或自托管数据。
2. **自托管 workspace 隔离**：同一数据库同时存在平台租户与自托管对象/协传时，`hosting_workspace` 仅返回自托管摘要，平台运营快照仅返回该租户摘要，两者互不泄漏。
3. **服务主体 files101 边界**：配置的平台服务主体仍禁止调用本地保存、协传启用、上传记账、停止协传等成员/设备所有者动作，返回 `HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN` 且不改变上传字节/协传状态。
4. **CLI 只读运营/导出**：`hosting-platform-status` 与 `hosting-platform-export` 输出 `objects=`/`contributions=` 计数与 `platform-object`/`platform-contribution` 公开摘要行；导出仍只读、不写库/审计、不含敏感内容/路径/存储引用。
5. **边界**：远程平台控制面仍 `DRAFT_NOT_FROZEN`；不实现远程 wire、强制接管或独立审批模型；不修改原生 r2 协议/既有数据库 schema/外部依赖。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-core/tests/hosting_platform_workspace.rs`：真实平台租户链 + 自托管链同时存在，要求平台运营快照含租户对象/协传摘要且不含自托管数据、`hosting_workspace` 仅含自托管摘要、以及平台服务主体对 `save_hosting_object_local`/`enable/upload/stop_contribution` 全部拒绝。实现前运行 `cargo test -p asend-core --test hosting_platform_workspace --locked --offline` 退出 **101**（`HostingPlatformOpsSnapshot` 缺 `objects`/`contributions` 字段，`evidence/HOST-20/red-platform-workspace.log`）。
- 实现后修正测试辅助函数 clippy 提示（移除多余 `let`/临时辅助函数，保留 `Duration` 导入），无产品跳过。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - `HostingPlatformOpsSnapshot` 新增 `objects: Vec<HostingObjectSummary>`、`contributions: Vec<HostingContributionSummary>`；
  - 提取 `hosting_object_summary` / `hosting_contribution_summary` 复用，`hosting_workspace` 与平台运营快照共用公开摘要映射；
  - `hosting_platform_ops_snapshot` 读取 `HostingTenantScope::Tenant(tenant_id)` 的对象/协传并校验 `tenant_id == Some(tenant_id)` 后排序返回，不读取内容字节/存储引用。
- `crates/asend-cli/src/hosting_cli.rs`：
  - `print_platform_snapshot_items` 新增 `platform-object` / `platform-contribution` 公开行；
  - `hosting-platform-status` / `hosting-platform-export` 摘要增加 `objects=`、`contributions=`；导出继续 `write_performed=false`。
- `crates/asend-cli/tests/hosting_platform_ops_cli.rs`：断言 status/export 输出对象摘要与 counts，继续断言秘密/源路径/storage_ref 不出现、导出前后 `hosting.sqlite` 字节不变。
- `crates/asend-core/tests/architecture.rs`：守卫补充 CLI 对象/协传输出与 counts 字段，architecture 保持 29 passed。
- `docs/adr/ADR-007-hosting-remote-control.md`：说明本地只读运营快照/导出包含租户内公开对象/协传摘要但不含正文/路径/storage_ref；远程控制面仍 `DRAFT_NOT_FROZEN`。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_platform_workspace --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-20/green-platform-workspace.log`）。
- `cargo test -p asend-core --test hosting_platform_workspace --test hosting_platform_ops --test hosting_platform --test hosting_acceptance --test hosting_revocation --test hosting_contribution_lifecycle --locked --offline`：退出 **0**（`evidence/HOST-20/core-regression.log`）。
- `cargo test -p asend-cli --test hosting_platform_ops_cli --test hosting_platform_cli --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-20/cli-platform.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**29 passed**（`evidence/HOST-20/architecture.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-20/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-20/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-20/ci-check.log`、`ci-check.exit`）；**110 个测试结果合计 381 passed、0 failed**；openspec **127 passed**。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-20/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 平台只读运营视图新增公开对象/协传摘要，但仍不读取/导出内容正文、密钥、路径、`storage_ref`；平台服务主体仍不能执行 files101 用户/设备所有者动作；租户隔离与本地 workspace 隔离已验证。
- 远程平台控制面契约仍 `DRAFT_NOT_FROZEN`；真实远程平台节点、公网入口、独立审批、强制接管/租约回收、跨机平台部署仍 `NOT_RUN`。
- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、真实外部存储/CDN、附件25 故障/容量演练、Windows/macOS/移动/Tauri/独立实现仍 `NOT_RUN`。

## 5. 回退方式

删除：

- `crates/asend-core/tests/hosting_platform_workspace.rs`
- `evidence/HOST-20/`、`evidence/HOST-20.md`

还原：

- `crates/asend-core/src/app/hosting.rs` 的 snapshot 字段、摘要 helper 重构与读取逻辑
- `crates/asend-cli/src/hosting_cli.rs` 的 `platform-object`/`platform-contribution` 输出与 counts 字段
- `crates/asend-cli/tests/hosting_platform_ops_cli.rs` 新断言、`crates/asend-core/tests/architecture.rs` 守卫
- `docs/adr/ADR-007-hosting-remote-control.md` 本卡说明、`tasks.md`/`implementation-plan.md` 与 `WORK.md` 本轮记录

不改任何数据库 schema，不删除历史记录/用户文件/证据，不触碰 `evidence/UI-GUIDE-01/`。
