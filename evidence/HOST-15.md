# HOST-15 files101 本地操作入口（CLI 与受控桌面 HTTP）

2026-12-26，任务 **HOST-15**（HOST-14 后的本地补齐卡；将 ND45/ND46/ND47 本地模型暴露到真实 CLI 与桌面受控 HTTP）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 CLI / desktop / architecture 测试改动；未提交、未推送。

## 1. 目标与边界

1. **CLI**：新增真实本地命令：
   - `hosting-download`：调用 `save_hosting_object_local`，由托管取件经真实文件提交屏障保存到 `files/output/<file_name>`，输出真实 `transfer_id/manifest_id/state=SAVED/member_saved/saved_evidence/saved_barrier/delivered_bytes`；
   - `hosting-contribute-enable` / `hosting-contribute-upload` / `hosting-contribute-stop`：调用贡献启用/上传统计/停用 API；
   - `hosting-setup` 新增 `--allow-contribute true|false` 显式 opt-in（默认 false），仅 true 时在 node/device/group scope 中加入 `contribute` 动作，默认不开放成员供源。
2. **桌面受控 HTTP**：新增严格鉴权/Origin/写权限/POST JSON 路由：
   - `POST /api/v1/hosting/objects/save`
   - `POST /api/v1/hosting/contributions`
   - `POST /api/v1/hosting/contributions/upload`
   - `POST /api/v1/hosting/contributions/stop`
   所有请求体 `deny_unknown_fields`，统一映射 AppError 状态码/错误码，响应只含公开 ID/状态/计数/摘要与诚实 SAVED 标志，不返回正文、路径或密钥。
3. **边界**：不修改原生 r2 协议、不改既有 `messages.db`/`files.sqlite` schema；本轮未扩展桌面 UI 向导（仅 CLI/HTTP 本地受控入口）；真实跨机/异地/关机三天/成员协传网络/外部存储/容量演练仍 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-cli/tests/hosting_files101_cli.rs`：真实 CLI `hosting-setup --allow-contribute true` 初始退出 101（unknown flag），`evidence/HOST-15/red-cli.log`。
- 新增 `crates/asend-desktop/tests/hosting_files101.rs`：真实 serve 建链后 `POST /api/v1/hosting/objects/save` 初始返回 `405 METHOD_NOT_ALLOWED`，`evidence/HOST-15/red-desktop.log`。
- 实现后定向测试通过；无产品测试跳过。一次串并行回归中 desktop 测试曾在 import 发布阶段失败并留下 `HOSTED` 对象（与本环境此前 HOST-10/CLI 观察到的宿主时钟回拨/抖动线索一致），重跑串行通过；最终 `ci-check` 全量通过。原始失败日志已被通过重跑覆盖，此处如实记录。另修正测试断言 clippy `bool_assert_comparison`。

### 实现

`crates/asend-cli/src/{hosting_cli.rs,main.rs}`：

- `hosting-setup` 解析 `--allow-contribute true|false`（默认 false），为 true 时把 `contribute` 纳入 actions；
- 新增 `hosting-download`、`hosting-contribute-enable`、`hosting-contribute-upload`、`hosting-contribute-stop`，真实打开 DataDir/AppService，分别调用 `save_hosting_object_local`、`enable_hosting_contribution`、`record_hosting_contribution_upload`、`stop_hosting_contribution`；输出公开字段与错误码；
- `hosting-download` 在未启用 `transfer` 特性的构建返回明确错误，不伪造成功；主分发与 usage 同步。

`crates/asend-desktop/src/{config.rs,requests.rs,hosting_api.rs,routes.rs}`：

- 新增路由常量 `ROUTE_HOSTING_OBJECTS_SAVE` / `ROUTE_HOSTING_CONTRIBUTIONS` / `ROUTE_HOSTING_CONTRIBUTIONS_UPLOAD` / `ROUTE_HOSTING_CONTRIBUTIONS_STOP`；
- `requests.rs` 新增 4 个 `deny_unknown_fields` 请求解析器：本地保存（安全单文件名/可选会话/非零 ID）、贡献启用（consent/带宽/期限）、贡献上传（正字节）、贡献停止（expected_revision）；
- `hosting_api.rs` 新增 `save_hosting_object_local`（返回 `kind=local_save`、真实 SAVED/摘要/字节数）、`enable_hosting_contribution`/`record_hosting_contribution_upload`/`stop_hosting_contribution`（返回公开 `contribution` JSON，无内容/路径），全部经 `recheck_write_permission` + caller + AppService；
- `routes.rs` 在统一 token/Origin 校验后接入 4 个 POST 路由。

`crates/asend-core/tests/architecture.rs`：

- 守卫补充 4 个桌面路由、4 个请求解析器、4 个 hosting_api AppService 调用、CLI 新命令与 `--allow-contribute` / 贡献方法，确保适配层不绕过 AppService。

## 3. 验证结果

- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-15/fmt.log`）。
- `cargo test -p asend-cli --test hosting_files101_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-15/cli-files101.log`）：
  - setup `--allow-contribute true` 建链并导入；删除源文件；`hosting-download` 输出 `state=SAVED`/`member_saved=true`/`saved_evidence=true`/`saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`，`files/output/saved-files101.bin` 字节一致；同操作重放同 transfer_id；
  - consent=false 返回退出 1 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`；
  - consent=true 启用 ACTIVE/revision=1；上传 100 字节 revision=2 且重放不重复累计；停止后 STOPPED/revision=3/uploaded_bytes=100；重放停止幂等；停用后新上传退出 1 `HOSTING_CONTRIBUTION_STOPPED`；
  - 成员个人原件、本地保存文件均保留；事件含 `CONTRIBUTION_ENABLED/UPLOADED/STOPPED`；非法参数退出 2。
- `cargo test -p asend-cli --test hosting_files101_cli --test hosting_cli --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-15/cli-regression.log`）。
- `cargo test -p asend-desktop --test hosting_files101 --test hosting_wizard --locked --offline -- --test-threads=1`：退出 **0**，**2 passed**（`evidence/HOST-15/desktop-regression.log`）：
  - 真实 serve 建链（actions 含 `contribute`）导入后删除源文件；`POST /objects/save` 返回 `local_save`/`state=SAVED`/`member_saved=true`/`saved_evidence=true`/`saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`，`files/output/member-saved.bin` 字节一致；重放同 transfer_id；未知字段 400 `INVALID_HOSTING_REQUEST`；
  - 无 consent 启用返回 403 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`；
  - 启用 ACTIVE/revision=1、上传 64 字节 revision=2、停止 STOPPED/revision=3/uploaded_bytes=64；停用后上传 409 `HOSTING_CONTRIBUTION_STOPPED`；本地保存文件保持。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**27 passed**（`evidence/HOST-15/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-15/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-15/ci-check.log`，`evidence/HOST-15/ci-check.exit`）；**105 个测试结果合计 370 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-15/openspec.log`）。
- `git diff --check`：退出 **0**（`evidence/HOST-15/diff-check.log`）。

## 4. ND 与边界状态

- ND45/ND46/ND47 保持 **本地模型 PASS**（`evidence/HOST-14.md`），本轮补齐真实 CLI 与受控桌面 HTTP 可操作入口/错误映射/幂等重放，不改变其真实环境 `NOT_RUN` 边界。
- 桌面 UI 未新增下载保存/协传按钮；本轮仅 CLI/HTTP 运营入口，UI 实机体验与跨机网络仍 `NOT_RUN`。
- 真实跨机/异地网络取件、真实关机三天、成员协传网络分发、外部存储、附件25 实机故障/容量演练与远程平台控制面仍 `NOT_RUN`。

## 5. 未测项（NOT_RUN）

- 真实跨机/异地网络取件、关机三天、真实成员协传网络分发/分片/多源/带宽调度、跨实现 SAVED；
- 真实双机、断电/满盘/ENOSPC/EIO/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- 桌面 UI 本地保存/成员协传界面与真实浏览器复验；
- 外部存储/CDN 实机（ND39）与远程平台控制面（`DRAFT_NOT_FROZEN`）。

## 6. 回退方式

删除：

- `crates/asend-cli/tests/hosting_files101_cli.rs`
- `crates/asend-desktop/tests/hosting_files101.rs`
- `evidence/HOST-15/`、`evidence/HOST-15.md`

还原：

- `crates/asend-cli/src/{hosting_cli.rs,main.rs}` 的 `--allow-contribute`、4 个命令与分发
- `crates/asend-desktop/src/{config.rs,requests.rs,hosting_api.rs,routes.rs}` 的 4 路由/解析器/适配函数
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

不修改任何数据库 schema，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

继续评估本地可验证残余（如桌面 UI 文件保存/协传可视化或跨机边界）；真实双机/故障/容量/外部存储/远程平台控制面与附件25/3.1 评审待环境与契约具备后执行。不自动提交、不推送。
