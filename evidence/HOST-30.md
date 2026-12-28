# HOST-30 界面默认协传有效期不超过有效授权交集（真实 Chrome 回归发现 HOST-24 联动缺陷）

2026-12-27，任务 **HOST-30**（在 HOST-19～HOST-29 后重新执行真实 Chrome V07/V08/V09 回归，定位并修复 HOST-24 暴露的桌面 UI 默认协传有效期缺陷）。基线 `3140687`（工作区含 HOST-19～HOST-29 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

HOST-24 后端开始拒绝协传到期超过对象/分配保留期或有效授权最早到期。真实 Chrome V09 回归在 `contribution_enabled_from_ui` 失败：

- UI `enableHostingContributionFromUi` 在有效期输入留空时直接使用 `object.retention_until_ms`；
- 对象在授权创建之后导入，`retention_until_ms = object.created_ms + 600000` 会比 grants/lease 的 `expires_at_ms` 晚几十毫秒；
- 因此 UI 默认请求超出有效授权交集，后端诚实返回 `HOSTING_RETENTION_EXCEEDED`，界面无法从默认值启用成员协传（真实用户路径回归）。
- 修复第一版仅匹配 `grant.subject_node`，但桌面 HTTP 投影 JSON 使用 `grant.node_id`；V09 仍失败，临时调试捕获到 UI 状态 `启用协传失败：HOSTING_RETENTION_EXCEEDED`，随后兼容 `node_id || subject_node` 后通过。

## 2. 红灯与实现

### 红灯

- 重新构建 `asend-desktop`/`asend-cli` 后执行真实 Chrome `v09_live_contribution_expiry.mjs`，失败退出 1：`contribution_enabled_from_ui` 失败，前序真实群消息/对象发布/界面渲染/本地保存均通过（`evidence/HOST-30/red-v09-ui-default-expiry.log`）。
- 第一版修复后仍失败，调试确认投影 grant 字段为 `node_id`。

### 实现

- `crates/asend-desktop/assets/app.js`：
  - 新增 `hostingDefaultContributionExpiry(wizard, object)`：在有效期输入留空时取 `object.retention_until_ms` 与当前 active/granted 的 device_allow/group_delegation/runtime_permit 最早到期（按 assignment 的 node_id 与 group_id 匹配，兼容 `node_id`/`subject_node` 字段）的较小值；
  - `enableHostingContributionFromUi` 默认使用该值；显式填写值仍提交后端校验；
  - 有效期输入提示更新为“对象保留期/有效授权最早到期较小值”；
  - 不改后端 HOST-24 校验、schema、协议或依赖。
- `crates/asend-core/tests/architecture.rs` 桌面 files101 UI 守卫补充 `hostingDefaultContributionExpiry`（保持 29 项）。
- `docs/adr/ADR-009-hosting-files101-local-model.md` 补充 HOST-30 第 10 节。

## 3. 验证结果

- 重新构建：`cargo build -p asend-desktop -p asend-cli --locked --offline` 退出 0（`evidence/HOST-30/build.log`、`build-after-ui-fix.log`）。
- 真实 Chrome 回归（本地回环双 serve + 真实 Chrome）：
  - V09：退出 0，**14/14 checks true**（`evidence/HOST-30/v09.log`，2 张截图 `live-v09/`）；
  - V08：退出 0，**23/23 checks true**（`evidence/HOST-30/v08.log`，4 张截图 `live-v08/`）；
  - V07：退出 0，**25/25 checks true**（`evidence/HOST-30/v07.log`，5 张截图 `live-v07/`）；
  - `frontend_contract.mjs`：退出 0（`evidence/HOST-30/frontend-contract.log`）。
- `cargo fmt --all -- --check`：退出 0（`evidence/HOST-30/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 0（`evidence/HOST-30/clippy.log`）。
- `./scripts/ci-check.sh`：退出 0（`evidence/HOST-30/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 390 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 0（`evidence/HOST-30/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 真实 Chrome 回归为本地回环双 serve + 本机 Windows Chrome via WSL 的真实浏览器验证（`evidence/HOST-30/live-v07`～`live-v09` 新截图），不是真实双机/异地网络/断电/容量演练。
- 真实双机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地界面/后端边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-desktop/assets/app.js` `hostingDefaultContributionExpiry` 及 `enableHostingContributionFromUi` 默认有效期逻辑与提示文案
- `crates/asend-core/tests/architecture.rs` 新增守卫 needle
- `docs/adr/ADR-009-hosting-files101-local-model.md` HOST-30 第 10 节
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-30/`、`evidence/HOST-30.md`

不还原 HOST-24 后端校验；不改数据库 schema，不删除历史记录/用户文件/历史截图，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-29 改动。
