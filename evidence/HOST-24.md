# HOST-24 成员协传有效期不得超过有效授权交集（HOST 2.3 授权期限/状态诚实边界）

2026-12-27，任务 **HOST-24**（补齐 HOST 2.3 授权期限与状态诚实边界：成员协传有效期不得超过当前有效三层授权链的最早到期时间，避免展示/保存超出授权寿命的 ACTIVE 协传）。基线 `3140687`（工作区含 HOST-19～HOST-23 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

`enable_hosting_contribution` 仅校验协传到期不超过对象/分配保留期（以及带宽不超过有效授权交集），未校验是否超过当前有效 device_allow / group_delegation / runtime_permit 的最早到期时间。

由于分配保留期由 permit 的 `retention_ms` 决定，可能明显晚于授权自身的 `expires_at_ms`：授权到期后协传记录仍保持 `ACTIVE`，UI/投影显示“有效期较晚的正在供源”，但上传会被授权链拒绝；与“能力/有效期/状态按真实授权证据展示”和 HOST-18 失效收口语义不一致。

## 2. 红灯与实现

### 红灯

新增 `crates/asend-core/tests/hosting_contribution_bounds.rs`：

- `contribution_expiry_cannot_outlive_the_narrowest_active_grant_and_expires_at_the_boundary`：
  - 设备/群委派到期时间 `now+500s`，运行许可到期时间 `now+300s`（有效交集最早到期），对象保留至 `now+500s`、分配保留至 `now+1000s`；
  - 期望请求协传到期 `now+300s+1ms` 返回 `HOSTING_RETENTION_EXCEEDED`，不创建协传记录/事件；
  - 恰好 `now+300s` 可创建 `ACTIVE` 并可上传 32 字节；
  - 在该共同边界时下一次上传诚实返回 `HOSTING_CONTRIBUTION_EXPIRED`，记录转为 `EXPIRED` 且已上传字节 32 保留。
- 修复前退出 **101**：超限请求被接受并返回 `ACTIVE` 协传（`evidence/HOST-24/red-contribution-bounds.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs` `enable_hosting_contribution`：
  - 复用 `active_hosting_grants(&assignment, now)` 结果同时计算有效带宽上限与有效授权最早到期 `effective_expiry`；
  - 协传到期只要超过对象保留期、分配保留期或 `effective_expiry` 任一者即返回 `HOSTING_RETENTION_EXCEEDED`（不创建记录/不写事件）；
  - 不改变 `expire_hosting_records`/上传/停止的既有失效失败码与原件保留语义；
  - 不改数据库 schema、协议、CLI/UI 或外部依赖。
- 更新两个既有桌面测试夹具：`hosting_contribution_lifecycle.rs`、`hosting_workspace.rs` 中协传到期由对象 `retention_until_ms`（因对象创建时间略晚于测试 `now`，可能比授权到期多几毫秒）改为夹具的 `expires`（授权与租约已有到期时间）；断言同步。产品边界不放宽。
- `docs/adr/ADR-009-hosting-files101-local-model.md` 补充 HOST-24 第 7 节。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_contribution_bounds --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-24/green-contribution-bounds.log`）。
- 核心定向回归：`hosting_contribution_bounds`（1）、`hosting_contribution_lifecycle`（2）、`hosting_files101`（4）、`hosting_platform_workspace`（1）、`hosting_revocation_recovery`（2）全部通过（`evidence/HOST-24/core-regression.log`）。
- 桌面定向回归：`hosting_contribution_lifecycle`、`hosting_files101`、`hosting_workspace` 全部通过（`evidence/HOST-24/desktop-regression.log`）。首次 `ci-check.sh` 因两处桌面夹具请求超出授权到期而失败，修正夹具后通过，未放宽产品校验。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-24/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-24/clippy.log`）。
- `./scripts/ci-check.sh`：最终退出 **0**（`evidence/HOST-24/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 386 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-24/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次为本地逻辑时钟/持久化模型验证，非真实时钟回拨/跨机/权限故障演练；真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地授权期限/状态诚实边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` `enable_hosting_contribution` 的 `active_grants`/`effective_expiry` 校验
- `crates/asend-core/tests/hosting_contribution_bounds.rs`（删除）
- `crates/asend-desktop/tests/hosting_contribution_lifecycle.rs` 与 `hosting_workspace.rs` 夹具到期值
- `docs/adr/ADR-009-hosting-files101-local-model.md` HOST-24 说明
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-24/`、`evidence/HOST-24.md`

不改数据库 schema，不删除历史记录/用户文件/已有协传记录，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-23 改动。
