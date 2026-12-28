# HOST-19 撤销/失效分配下的 files101 对象入口收口

2026-12-27，任务 **HOST-19**（补齐 HOST-16/HOST-18 后真实 UI 缺口：分配撤销后对象仍为 `PUBLISHED`，原界面仍显示“保存到本机/允许协传此对象”可点击入口，与实际服务拒绝矛盾）。基线 `3140687`（HOST-00～HOST-18 已提交推送）；此卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 问题与目标

- 分配撤销后 `cleanup` 之前对象元数据仍可为 `PUBLISHED`；`save_hosting_object_local` / `retrieve` 会因 `HOSTING_ASSIGNMENT_REVOKED` 拒绝，但桌面 `renderHostingFiles101` 仅按对象状态渲染按钮，向用户显示了不可用入口，违反“未授权/不可用项不显示为可用”的诚实投影原则。
- 目标：仅当对象所属 assignment 状态为 `ACTIVE` 且对象为 `PUBLISHED` 时显示保存/协传入口；撤销、过期、未激活或找不到 assignment 对象仍可显示元数据用于核对，但明确标记“所属托管分配为 X：保存/协传入口已关闭；清理前不会显示为可取件”，不提供可点击操作。

## 2. 红灯与实现

### 红灯

- 扩展真实 Chrome 脚本 `crates/asend-desktop/tests/v09_live_contribution_expiry.mjs`：在真实分配撤销并刷新 UI 后，除检查协传 `EXPIRED` 外，要求对应对象卡片不存在的保存/协传按钮且显示关闭说明。先在旧 UI 上运行 `node crates/asend-desktop/tests/v09_live_contribution_expiry.mjs` 退出 **1**：`save=true, contribute=true`，实际仍显示“保存到本机/允许协传此对象”（`evidence/HOST-19/red-revoked-object-ui.log`）。

### 实现

- `crates/asend-desktop/assets/app.js`：
  - `renderHostingFiles101` 从真实 `wizard.health.items` 建立 `assignment_id -> assignment_state` 映射；
  - 将 `PUBLISHED` 对象分为 `ACTIVE` 分配下的可取件对象与不可用分配对象；
  - 仅对 `ACTIVE` 对象渲染保存/协传按钮；不可用对象卡片显示分配状态、真实大小/保留期/对象 ID 与“保存/协传入口已关闭”警告，无操作按钮；缺失 assignment 映射按 `UNKNOWN` fail-closed；
  - 对象区提示更新为“仅 ACTIVE 分配下的已发布对象显示保存/协传入口；未发布、撤销、过期或未激活分配不提供入口”。
- `crates/asend-core/tests/architecture.rs`：守卫补充上述 UI 过滤文案与入口关闭检查，architecture 保持 29 passed。
- HOST-18 的 v09 脚本新增该回归断言（当前 14 checks）；HOST-18 历史日志/截图仍保留原状（截图已从已提交历史恢复，本卡截图独立写入 `evidence/HOST-19/live/`）。

## 3. 验证结果

- `node crates/asend-desktop/tests/v09_live_contribution_expiry.mjs`（`V09_OUT_DIR=evidence/HOST-19/live`）：退出 **0**，**14/14 checks true**（`evidence/HOST-19/green-v09.log`）：
  - 分配撤销后真实 UI 显示协传 `EXPIRED`、无停用按钮；对象卡片无保存/协传按钮且显示“所属托管分配为 REVOKED：保存/协传入口已关闭”；
  - 真实 API 继续拒绝新上传（409 `HOSTING_CONTRIBUTION_EXPIRED`），本地 SAVED 与个人原件保留；
  - 截图 `evidence/HOST-19/live/contribution-{active,expired}-1440.png`。
- `cargo build -p asend-desktop -p asend-cli --locked --offline`：退出 **0**（`evidence/HOST-19/build.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**29 passed**（`evidence/HOST-19/architecture.log`）。
- `node crates/asend-desktop/tests/frontend_contract.mjs`：退出 **0**（`evidence/HOST-19/frontend-contract.log`）。
- 真实 Chrome V08 回归：**23/23 checks true**（`evidence/HOST-19/live-v08-regression.log`）；V07 回归：**25/25 checks true**（`evidence/HOST-19/live-v07-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-19/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-19/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-19/ci-check.log`、`ci-check.exit`）；**109 个测试结果合计 380 passed、0 failed**；openspec **127 passed**。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-19/openspec.log`、`diff-check.log`）。

## 4. 边界与未测项（NOT_RUN）

- 本卡仅修复 UI 诚实呈现，不改变后端授权/取件/撤销/清理语义；API 本身仍拒绝撤销分配上的保存/协传。
- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、真实外部存储/CDN、附件25 故障/容量演练、Windows/macOS/移动/Tauri/独立实现、远程平台控制面仍 `NOT_RUN`。

## 5. 回退方式

删除 `evidence/HOST-19/`、`evidence/HOST-19.md`；还原：

- `crates/asend-desktop/assets/app.js` 的 `renderHostingFiles101` 分配状态过滤与不可用对象卡片/文案；
- `crates/asend-desktop/tests/v09_live_contribution_expiry.mjs` 新增的撤销对象入口断言；
- `crates/asend-core/tests/architecture.rs` 本卡守卫；
- ADR/任务/计划/WORK 本轮记录（ADR-009 如有补充）。

不改任何数据库 schema，不删除历史记录/用户文件，不触碰既有证据与 `evidence/UI-GUIDE-01/`。
