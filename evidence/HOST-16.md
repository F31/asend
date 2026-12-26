# HOST-16 files101 桌面投影与真实界面

2026-12-26，任务 **HOST-16**（HOST-15 后的本地补齐卡；把 files101 本地保存/成员协传接到真实桌面投影与群组托管向导）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core/desktop 源码、桌面资产与测试改动；未提交、未推送。

## 1. 目标与边界

1. **真实自托管投影**：`AppService::hosting_workspace` 在既有健康投影外列出当前自托管对象与成员协传记录；`GET /api/v1/hosting` 新增 `objects`/`contributions`，只含公开 ID/状态/大小/保留期/带宽/到期/已上传字节/修订等字段，不含存储引用、源路径、操作 ID、正文或密钥。
2. **真实桌面 UI**：桌面“群组托管”向导新增“成员取件与本地保存 / 成员协传”面板：
   - 仅对真实 `PUBLISHED` 对象显示保存入口；保存调用已有受控 `POST /api/v1/hosting/objects/save`，只有服务返回真实 `state=SAVED`/`saved_evidence=true`/`FILE_COMMIT_BARRIER_COMPLETED` 才显示成功和字节/transfer；
   - 协传默认关闭且同意复选框默认不勾选；未勾选时 UI 拒绝发起且不产生协传记录（下载/保存不会自动开启协传）；
   - 启用后展示群组、对象、成员、最大带宽、有效期时间戳、已上传字节、状态/revision；刷新后显示真实上传计数；
   - 停用调用真实 `/api/v1/hosting/contributions/stop`（按真实 revision），展示 `STOPPED` 与保留的上传字节，并明确不删除个人原件或已保存副本。
3. **边界**：不修改原生 r2 协议、不改既有 `messages.db`/`files.sqlite` schema、不新增表或外部 crate；本卡是本地单机真实 UI 验证，真实跨机/异地/关机三天/成员协传网络/外部存储/CDN/附件25 故障容量与远程平台控制面仍 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 先新增 `crates/asend-desktop/tests/hosting_workspace.rs`：真实 serve 建链、导入并删除源文件后要求 `/api/v1/hosting` 含仅公开的 `objects`/`contributions` 并在保存/启用/上传/停用后反映真实状态。实现前运行 `cargo test -p asend-desktop --test hosting_workspace --locked --offline` 退出 **101**：`objects projection missing`（日志 `evidence/HOST-16/red-workspace.log`）。
- 实现中首次测试因传入 `conversation_id` 到未建立会话的测试夹具返回 `404 CONVERSATION_NOT_FOUND`；确认是该夹具没有会话记录后改为未绑定会话的本地保存（真实 UI 测试使用真实群会话并验证成功），不是产品跳过。

### 实现

- `crates/asend-core/src/app/{hosting.rs,mod.rs}`：
  - 新增并导出 `HostingObjectSummary`、`HostingContributionSummary`、`HostingWorkspaceProjection`；
  - 新增 `AppService::hosting_workspace()`：健康投影保持原语义；自托管对象/协传读取遇到存储错误时返回诚实不可用投影与空列表，不伪造；排序稳定；摘要刻意省略正文/源路径/存储引用/操作 ID/租户等敏感细节（只保留公开字段）。
- `crates/asend-desktop/src/hosting_api.rs`：
  - `hosting_health_json` 改经 `state.app.hosting_workspace`，新增 `hosting_object_summary_json`/`hosting_contribution_summary_json`，在 `/api/v1/hosting` 顶层输出 `objects` 与 `contributions`。
- `crates/asend-desktop/assets/{app.js,style.css}`：
  - 向导新增 `hosting-files101` 面板与成员域/Peer、保存文件名、协传最大带宽、到期时间戳（留空用所选对象保留期）、显式同意复选框；
  - 渲染真实已发布对象与协传记录；保存/启用/停用均调用既有受控 POST 路由并展示真实错误码/状态；停用后保留记录、上传字节与本地文件；样式补充面板布局。
- `crates/asend-core/tests/architecture.rs`：守卫补 `hosting_workspace` 摘要类型/方法、桌面摘要序列化与禁含敏感字段、UI 控件 ID/路由/文案。
- 新增真实 Chrome 脚本 `crates/asend-desktop/tests/v08_live_hosting_files101.mjs`：真实双 serve 建群消息、真实托管导入后删源、真实浏览器操作保存/同意/启用/上传计数刷新/停用，检查输出文件字节、个人原件/已保存副本保留及停用后上传 409，保存 4 张 1440×900 截图。

## 3. 验证结果

- `cargo test -p asend-desktop --test hosting_workspace --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-16/green-workspace.log`）。
- `cargo test -p asend-desktop --test hosting_workspace --test hosting_files101 --test hosting_wizard --test snapshot --locked --offline -- --test-threads=1`：退出 **0**，**12 passed**（`evidence/HOST-16/desktop-regression.log`）。
- `cargo build -p asend-desktop -p asend-cli --locked --offline`：退出 **0**（`evidence/HOST-16/build.log`）。
- `node crates/asend-desktop/tests/v08_live_hosting_files101.mjs`：退出 **0**，**23/23 checks true**（`evidence/HOST-16/live-v08.log`）：
  - 真实群消息与托管发布成功；源删除后 UI 显示 `PUBLISHED` 对象大小/保留期/ID；
  - 默认同意未勾选、无协传记录；未勾选点击启用被 UI 拒绝且真实 API 无协传记录；
  - 勾选同意后真实创建 `ACTIVE` 协传，卡片显示群组/对象/100000 bps/到期时间戳/已上传 0；
  - 服务端真实记录上传 48 字节后 UI 刷新显示“已上传：48 字节”；
  - UI 保存返回真实 `state=SAVED`/`saved_evidence=是`/`delivered_bytes`/`transfer`，`files/output/ui-saved.bin` 字节一致；
  - UI 停用后真实 API 为 `STOPPED`/`uploaded_bytes=48`/`revision=3`，本地保存文件与成员个人原件保持不变，停用后新上传返回 409 `HOSTING_CONTRIBUTION_STOPPED`；
  - 截图：`evidence/HOST-16/live/files101-{objects,consent-required,saved-active-contribution,stopped}-1440.png`。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**27 passed**（`evidence/HOST-16/architecture.log`）。
- `node crates/asend-desktop/tests/frontend_contract.mjs`：退出 **0**（`evidence/HOST-16/frontend-contract.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-16/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-16/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-16/ci-check.log`、`ci-check.exit`）；**106 个测试结果合计 371 passed、0 failed**；openspec **127 passed**。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-16/openspec.log`、`diff-check.log`）。

## 4. ND 与边界状态

- ND45/ND46/ND47 保持本地模型 PASS（`evidence/HOST-14.md`），本轮补齐真实桌面投影与 UI 操作入口；真实跨机/异地网络取件、真实关机三天、成员协传网络分发/分片/多源/带宽调度、跨实现 SAVED、外部存储/CDN 与附件25 故障/容量演练仍 `NOT_RUN`。
- UI 不把下载/保存显示为已同意协传；不伪造上传字节；不虚构健康、离线可用或 SAVED。

## 5. 未测项（NOT_RUN）

- 真实跨机/异地网络取件、关机三天、真实成员协传网络分发/分片/多源/带宽调度、跨实现 SAVED；
- 真实双机、断电/满盘/ENOSPC/EIO/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- 外部存储/CDN 实机（ND39）与远程平台控制面（`DRAFT_NOT_FROZEN`）。

## 6. 回退方式

删除：

- `crates/asend-desktop/tests/hosting_workspace.rs`
- `crates/asend-desktop/tests/v08_live_hosting_files101.mjs`
- `evidence/HOST-16/`、`evidence/HOST-16.md`

还原：

- `crates/asend-core/src/app/{hosting.rs,mod.rs}` 的 workspace 摘要类型/方法与导出
- `crates/asend-desktop/src/hosting_api.rs` 的 workspace 摘要序列化与 `/api/v1/hosting` 新字段
- `crates/asend-desktop/assets/{app.js,style.css}` 的 files101 面板与文案/样式
- `crates/asend-core/tests/architecture.rs` 本卡守卫
- ADR-009 第 4 节、`tasks.md`/`implementation-plan.md` 与 `WORK.md` 本轮记录

不修改任何数据库 schema；不触碰既有证据与 `evidence/UI-GUIDE-01/`；回退不删除用户已保存文件。

## 7. 下一步

继续按本地可验证残余推进（HOST-17 清理受控内容擦除），并保持真实跨机/故障/容量/外部存储/远程平台控制面与附件25、3.1 评审 `NOT_RUN`；不自动提交、不推送。
