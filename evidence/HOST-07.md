# HOST-07 自托管 CLI 与桌面 UI 群组托管向导

2026-12-26，任务 **HOST-07**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-06）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core/desktop/CLI/前端/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

提供真实、可操作的自托管托管入口，不引入新 UI 框架、不重建既有 V01～V06 UI、不伪造入口或健康：

1. **CLI**：`hosting-setup`、`hosting-status`、`hosting-events`、`hosting-revoke`、`hosting-cleanup`，经 `AppService` 真实读写 `hosting.sqlite` 与本地内容存储。
2. **桌面受控 HTTP**：新增分配创建、租约获取、单文件导入发布、授权撤销、分配撤销、清理端点；全部 token + 同源 Origin + 写权限复核 + 严格解析/错误映射。
3. **桌面 UI 向导**：群管理“群组托管”真实入口；选项 → 预览影响（不写入）→ 确认（真实顺序写入）→ 完成检查（真实投影逐项状态/原因码）→ 撤销（真实撤销+诚实部分清理）；支持错误展示与重试；无假入口。
4. **完成检查诚实性**：真实返回未验证的可达性/信任显示 unknown，整体 `available=false` 时不显示为通过；清理显示 `complete=false`、`user_local_copies_removed=false` 与未验证/未执行义务。

未实现 HOST-08+ 平台服务主体/租户运营/远程控制面；未实现跨机/网络取件、对象单独取件 UI、续期/重新配置/迁移 UI。

## 2. 红灯（先写失败测试）

- **core 导入**：新增 `hosting_content.rs` 的 `HostingFileImportRequest`/`import_hosting_file` 测试，实现前退出 **101**（缺类型/方法，`evidence/HOST-07/red-core-import-compile.log`）；首次实现后同操作重放误报 `OPERATION_CONFLICT`（`evidence/HOST-07/red-core-import.log`），修复 prepare 幂等字段比较后通过。
- **desktop HTTP**：新增 `crates/asend-desktop/tests/hosting_wizard.rs`，新路由初始返回 `405 METHOD_NOT_ALLOWED`（`evidence/HOST-07/red-desktop-wizard.log`）。
- **CLI**：新增 `crates/asend-cli/tests/hosting_cli.rs`，命令未实现时 `hosting-setup` 走未知命令退出 **2**（`evidence/HOST-07/red-cli-hosting.log`）。

## 3. 实现内容

### 3.1 core 导入与幂等修复

- `crates/asend-core/src/app/hosting.rs`：
  - 新增 `HostingFileImportRequest` 与 `import_hosting_file`：校验 caller/活跃群成员/写授权后先读取来源文件（缺失/不可读返回 `HOSTING_SOURCE_UNAVAILABLE` 且不创建任何对象），复算单文件 manifest/final digest，按分配剩余保留期钳制对象保留期，复用 `prepare_hosting_object` / `copy_hosting_object_replica` / `publish_hosting_object`，失败修正来源后同操作可重试，成功返回 `PUBLISHED` 对象。
  - 新增 `prepare_hosting_object_mode` 以支持导入保留期钳制；直接 `prepare_hosting_object` 仍对超分配保留期返回 `HOSTING_RETENTION_EXCEEDED`。
  - 修复 `assignment_matches_request` 不比较可能被后续租约动作改写的 `operation_id`，使“创建分配→获取租约→重放创建分配”仍幂等；修复 `object_matches_prepare` 同理，支持导入重放。
  - 健康投影新增 `HostingGrantSummary` 顶层 `grants`（`grant_id/kind/node_id/group_id/actions/state/revision/expires_at_ms`）与 `HostingAssignmentHealth.revision`，供向导展示与撤销使用。
- `crates/asend-core/src/app/mod.rs` 导出 `HostingFileImportRequest`、`HostingGrantSummary`。

### 3.2 桌面受控 HTTP

- `crates/asend-desktop/src/config.rs` 新增路由：
  - `POST /api/v1/hosting/assignments`
  - `POST /api/v1/hosting/assignments/revoke`
  - `POST /api/v1/hosting/leases`
  - `POST /api/v1/hosting/objects/import`
  - `POST /api/v1/hosting/grants/revoke`
  - `POST /api/v1/hosting/cleanup`
- `crates/asend-desktop/src/requests.rs`：严格 `deny_unknown_fields` 解析器、非零 ID/代次/修订校验、source_path 长度与控制字符校验。
- `crates/asend-desktop/src/hosting_api.rs`：处理函数全部 `recheck_write_permission` + Desktop `CallerContext` + `AppService`；严格输出 assignment/lease/object/cleanup JSON；撤销响应 `status=revoked`；清理响应 `status=partial` 与诚实义务字段。
- `GET /api/v1/hosting` 输出新增 item `revision` 与顶层 `grants`。

### 3.3 CLI

- 新增 `crates/asend-cli/src/hosting_cli.rs`，在 `main.rs` 接入：
  - `hosting-setup`：真实创建节点、设备许可、群委派、运行许可、分配、租约，可选 `--file` 导入发布；固定操作 ID 重试幂等，输出稳定 ID 字段。
  - `hosting-status`：只读打开真实数据目录，输出投影总状态、每项分配状态/健康/修订/8 项检查及授权摘要。
  - `hosting-events`：只读脱敏事件（kind/result/target/revision/at_ms）。
  - `hosting-revoke`：按 grant ID 或 assignment ID 撤销，校验 expected revision。
  - `hosting-cleanup`：输出 `complete=false`、`user_local_copies_removed=false` 与未完成义务。

### 3.4 桌面 UI 向导

- `crates/asend-desktop/assets/app.js`、`style.css`：
  - 启用群管理 `manage-hosting` 入口（真实按钮，不再是未实现占位）。
  - `openHostingWizard`：选项表单（设备端点、服务域/Peer、本机操作者域/Peer、存储配额、保留期、可选本机单文件路径、存储/取件服务选择）；明确提示不自动迁走私聊/旧附件/整群、不默认第三方上传/中继/公网、不自动改用来源。
  - `预览影响`：本地校验与确认预览（群、端点、服务主体、操作者、服务、配额、保留期、资料范围、风险提示）；不发出任何写请求；`返回修改` 不改记录。
  - `确认开通托管`：真实顺序调用节点/设备许可/群委派/运行许可/分配/租约/可选文件导入发布；缺源等错误显示真实错误码与 `重试确认`，保留同操作上下文；修正文件后真实重试成功。
  - 完成检查：重新读取 `GET /api/v1/hosting`，逐项渲染 8 项检查状态/原因码与整体状态；真实返回未知/不可用时显示“未完全通过”，不显示虚假健康/可用。
  - 撤销：真实撤销群委派（级联运行许可/分配）或分配，随后调用清理；显示 `complete=false`、`user_local_copies_removed=false` 与未验证用户本地副本义务。
  - 无假入口；既有不可用入口保持原样。

### 3.5 测试与架构守卫

- 新增/扩展：
  - `core/tests/hosting_content.rs` 第 5 项：导入缺源不建对象、同操作修正来源后重试成功、已发布、源删除后取回、无 `SAVED`。
  - `desktop/tests/hosting_wizard.rs`：真实 serve/群存储 HTTP 全链路（assignment/lease/import、GET grants/revision/replica healthy、assignment revoke+cleanup、group grant revoke 级联+cleanup partial、未知字段 400）。
  - `cli/tests/hosting_cli.rs`：真实 group-save/data-dir 下 setup/重放/status/events/revoke/cleanup/错误 flag。
  - `desktop/tests/v07_live_hosting.mjs`：真实双 serve + 真实 Chrome 25 项检查与 5 张 1440×900 截图。
  - 更新 `v04_info.mjs`、`v04_live_group.mjs` 将旧“托管未实现”断言改为真实入口与向导；`frontend_contract.mjs` 保持真实初始投影 mock。
  - `architecture.rs`：新增 HOST-07 core/HTTP/解析器/CLI/UI 守卫。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_content --locked --offline`：退出 **0**，**5 passed**（`evidence/HOST-07/core-content.log`）。
- `cargo test -p asend-desktop --test hosting_wizard --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-07/desktop-wizard.log`）。
- `cargo test -p asend-cli --test hosting_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-07/cli-hosting.log`）。
- 真实 Chrome + 真实服务脚本：
  - `node crates/asend-desktop/tests/v07_live_hosting.mjs`：退出 **0**，**25/25 passed**（`evidence/HOST-07/live-hosting.log`）：
    - 真实群消息送达并生成群会话；
    - 群管理“群组托管”入口启用；向导读取真实 unavailable 初始投影；
    - 预览显示配额/保留期/资料范围/风险提示且 API 无任何写入；
    - 故意使用不存在文件确认：真实返回 `HOSTING_SOURCE_UNAVAILABLE`，步骤未显示成功，真实节点/设备/群委派/运行许可/分配已落库但无对象；
    - 写入文件后点击真实重试：配置重放幂等，文件真实导入发布 `PUBLISHED`，API `replica_verification=healthy`，但 `available=false`、`state=degraded`、`reachability/trust=unknown`；
    - 页面完成检查显示“未完全通过”“副本校验：healthy”“可达：unknown”，不伪造可用；
    - 点击撤销：真实撤销群委派并级联运行许可/分配，清理返回并显示 `complete=false`、`user_local_copies_removed=false`、未验证本地副本义务；API 授权 revoked/分配 REVOKED。
  - 截图：`evidence/HOST-07/live/hosting-{options,preview,error-retry,complete-checks,revoked}-1440.png`。
- 前端行为回归：`v04_info.mjs` 41/41 退出 **0**（`evidence/HOST-07/v04-info.log`）；`frontend_contract.mjs` 退出 **0**（`evidence/HOST-07/frontend-contract.log`）。
- 真实 V04 回归：`v04_live_group.mjs` 23/23 退出 **0**（`V04_OUT_DIR=/tmp/opencode/v04-host07-reg`，未改写历史证据；`evidence/HOST-07/v04-live-group-regression.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**24 passed**（`evidence/HOST-07/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-07/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**92 个测试结果合计 339 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-07/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-08+：平台服务主体/租户隔离/平台运营/远程控制面未实现；默认公网/第三方上传/中继入口未实现且保持关闭。
- CLI/HTTP 仅本机回环单机自托管；未验证跨机/双机/真实远端平台节点/公网入口/独立实现。
- 向导完成检查依赖本地真实健康投影；节点可达性/可信/绑定在本机可能保持 `unknown`，未从另一台真实端点验证服务/取件；对象单独取件 UI、重新配置/续期/迁移 UI 未实现。
- 清理仍不物理删除 `hosting-objects` 字节，不验证/不声称删除用户本地或其他设备副本。
- 真实断电/满盘/弱网、Windows/macOS 真机、移动、Tauri/WebView、时钟回拨/休眠唤醒仍 `NOT_RUN`；真实 Chrome 验证仅在 Linux/WSL + 现有 Chrome 环境执行。

## 6. 回退方式

删除：
- `crates/asend-cli/src/hosting_cli.rs`
- `crates/asend-cli/tests/hosting_cli.rs`
- `crates/asend-desktop/tests/hosting_wizard.rs`
- `crates/asend-desktop/tests/v07_live_hosting.mjs`
- `evidence/HOST-07/`、`evidence/HOST-07.md`

还原：
- `crates/asend-core/src/app/{hosting.rs,mod.rs}` HOST-07 导入/健康摘要/revision 与幂等修复
- `crates/asend-desktop/src/{config.rs,requests.rs,routes.rs,hosting_api.rs}` 新受控端点与投影字段
- `crates/asend-desktop/assets/{app.js,style.css}` 托管向导与入口
- `crates/asend-desktop/tests/{v04_info.mjs,v04_live_group.mjs,frontend_contract.mjs}` 断言/mock
- `crates/asend-cli/src/main.rs` 命令分发/模块声明
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-08**：先写失败测试，实现平台服务主体/租户隔离（默认关闭、显式 opt-in、跨租户拒绝、服务主体不持群主凭据、审计/清理隔离）；不实现 HOST-09+ 远程契约/容量收口。本轮单卡停止，不自动提交、不推送。
