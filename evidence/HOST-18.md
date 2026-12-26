# HOST-18 成员协传到期与撤销/清理级联

2026-12-26，任务 **HOST-18**（补齐 HOST-14/HOST-16 协传生命周期：到期扫描、分配撤销/清理级联、失效后上传/停止拒绝与真实 UI 失效展示）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core 应用逻辑、UI 提示、测试与文档改动；未提交、未推送。

## 1. 目标与边界

1. **到期扫描**：`expire_hosting_records` 在既有 grant/assignment/object 过期外扫描 Active 协传；若协传自身到期，或所属 assignment 非 Active/保留期结束，或对象非 Published/保留期结束，则持久化标记 `EXPIRED`（revision+1，记录 `CONTRIBUTION_EXPIRED` 事件），结果新增 `expired_contributions` 计数；重复扫描幂等、不重复事件。
2. **撤销/清理级联**：分配撤销（含 device/group/permit 授权撤销触发的级联）和清理对仍 Active 的协传执行同一失效收口；已失效记录、`uploaded_bytes` 与事件保留；清理仍按 HOST-17 擦除受控字节但不删除成员个人原件或已保存副本。
3. **失效后拒绝**：协传失效后新的上传记录返回 `HOSTING_CONTRIBUTION_EXPIRED` 且不增加已上传字节；停止请求对失效协传返回同一错误而不是把它伪装成成功停用；主动停止后仍保持 `HOSTING_CONTRIBUTION_STOPPED` 语义。
4. **真实 UI**：桌面协传面板对 `EXPIRED` 显示诚实失效提示（保留已上传字节记录、不再接受新上传、不删除本机原件或已保存副本），并移除停用按钮；不将失效协传显示为可继续供源。
5. **边界**：不修改原生 r2 协议、不改既有 `messages.db`/`files.sqlite` schema、不新增表或外部 crate；不改变 HOST-14 默认关闭/显式同意/原件保留语义；真实跨机/异地/关机三天/成员协传网络/外部存储/附件25 故障容量仍 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 先新增 `crates/asend-core/tests/hosting_contribution_lifecycle.rs` 2 项（到期扫描标记 EXPIRED 且保留字节/拒绝新上传与停止/幂等；分配撤销级联 EXPIRED、上传记录与本地 SAVED/原件保留、清理后记录仍保留且事件只有一次）。实现前运行 `cargo test -p asend-core --test hosting_contribution_lifecycle --locked --offline` 退出 **101**（`HostingExpiryOutcome` 缺 `expired_contributions` 字段，`evidence/HOST-18/red-contribution-lifecycle.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - `HostingExpiryOutcome` 增加 `expired_contributions: usize`；
  - `expire_hosting_records` 在对象过期后检查所有 Active 协传（协传到期、assignment 非 Active/保留期结束、object 非 Published/保留期结束）并调用失效收口；
  - 新增 `expire_contribution_record`（revision+1、state=EXPIRED、事件 `ContributionUpdated`/`CONTRIBUTION_EXPIRED`）与 `expire_contributions_for_assignment`（按 assignment 幂等级联）；
  - `revoke_assignment_record` 在撤销成功与已撤销重放分支调用级联失效；`cleanup_hosting_assignment` 对遗留 Active 协传兜底失效并标记清理变更；
  - `record_hosting_contribution_upload`/`stop_hosting_contribution` 对 `Expired` 或到期点已过返回 `HOSTING_CONTRIBUTION_EXPIRED`（Active 但已到期时先持久化失效，避免继续显示 Active）；主动 `STOPPED` 行为不变。
- `crates/asend-desktop/assets/app.js`：协传卡片对 `EXPIRED` 追加失效说明，仍显示真实已上传字节/修订且不渲染停用按钮。
- `docs/adr/ADR-009-hosting-files101-local-model.md`：追加第 5 节 HOST-18 决定。
- `crates/asend-desktop/tests/hosting_contribution_lifecycle.rs`：真实 serve HTTP 场景（创建/上传/分配撤销后 GET `/api/v1/hosting` 显示 EXPIRED/bytes 保留；上传与停止返回 409 `HOSTING_CONTRIBUTION_EXPIRED`；清理擦除受控字节后记录保持 EXPIRED）。
- `crates/asend-desktop/tests/v09_live_contribution_expiry.mjs`：真实双 serve 群消息 + 真实 Chrome 界面：UI 启用并真实上传 32 字节、分配撤销后刷新显示 EXPIRED 文案/无停用按钮，API 拒绝新上传，本地 SAVED 与个人原件保留。
- `crates/asend-core/tests/architecture.rs`：新增生命周期/ADR/UI 守卫（architecture 共 29 项）。
- 修复记录：首次 clippy 报 `unnecessary_map_or`（建议 `is_none_or`），替换后 clippy 退出 0；无产品测试跳过。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_contribution_lifecycle --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-18/green-contribution-lifecycle.log`）。
- `cargo test -p asend-core --test hosting_contribution_lifecycle --test hosting_files101 --test hosting_cleanup_erasure --test hosting_revocation --locked --offline`：退出 **0**，**11 passed**（`evidence/HOST-18/core-regression.log`）。
- `cargo test -p asend-desktop --test hosting_contribution_lifecycle --test hosting_workspace --test hosting_files101 --test hosting_wizard --locked --offline -- --test-threads=1`：退出 **0**，**4 passed**（`evidence/HOST-18/desktop-regression.log`）。
- `cargo test -p asend-cli --test hosting_files101_cli --test hosting_cli --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-18/cli-regression.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**29 passed**（`evidence/HOST-18/architecture.log`）。
- `cargo build -p asend-desktop -p asend-cli --locked --offline`：退出 **0**（`evidence/HOST-18/build.log`）。
- `node crates/asend-desktop/tests/v09_live_contribution_expiry.mjs`：退出 **0**，**13/13 checks true**（`evidence/HOST-18/live-v09.log`）：
  - 真实 UI 保存真实 SAVED、启用协传、服务端上传 32 字节后 UI 显示；
  - 分配撤销后 UI 显示 `EXPIRED` 与失效说明/保留 32 字节/无停用按钮，真实 API 状态 EXPIRED 且新上传 409 `HOSTING_CONTRIBUTION_EXPIRED`；
  - 本地已保存文件与成员个人原件保留；截图 `evidence/HOST-18/live/contribution-{active,expired}-1440.png`。
- `V08_OUT_DIR=/tmp/opencode/v08-regression node crates/asend-desktop/tests/v08_live_hosting_files101.mjs`：退出 **0**，**23/23 checks true**（`evidence/HOST-18/live-v08-regression.log`）。
- `node crates/asend-desktop/tests/frontend_contract.mjs`：退出 **0**（`evidence/HOST-18/frontend-contract.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-18/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-18/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-18/ci-check.log`、`ci-check.exit`）；**109 个测试结果合计 380 passed、0 failed**；openspec **127 passed**。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-18/openspec.log`、`diff-check.log`）。

## 4. ND 与边界状态

- ND45/ND46/ND47 本地模型与真实桌面 UI 保持 PASS；本轮补齐协传到期/撤销/清理后的诚实状态与 UI 展示，不改变真实环境 `NOT_RUN` 边界。
- 不伪造上传字节、不把失效协传显示为 ACTIVE、不删除成员个人原件或已保存副本。

## 5. 未测项（NOT_RUN）

- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、跨实现 SAVED；
- 真实双机、断电/满盘/ENOSPC/EIO/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- 外部存储/CDN 实机（ND39）与远程平台控制面（`DRAFT_NOT_FROZEN`）。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_contribution_lifecycle.rs`
- `crates/asend-desktop/tests/hosting_contribution_lifecycle.rs`
- `crates/asend-desktop/tests/v09_live_contribution_expiry.mjs`
- `evidence/HOST-18/`、`evidence/HOST-18.md`

还原：

- `crates/asend-core/src/app/hosting.rs` 的 `expired_contributions` 字段/扫描/级联 helper、撤销与清理调用、上传/停止 EXPIRED 拒绝
- `crates/asend-desktop/assets/app.js` 的 EXPIRED 说明
- `docs/adr/ADR-009-hosting-files101-local-model.md` 第 5 节、architecture 守卫、`tasks.md`/`implementation-plan.md` 与 `WORK.md` 本轮记录

不改任何数据库 schema；不删除历史上传事件/记录/用户文件；不触碰既有证据与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

继续评估本地可验证残余；真实双机/断电/满盘/ENOSPC/EIO/弱网/跨机撤销传播/外部存储/容量演练与附件25、3.1 评审待环境；不自动提交、不推送。
