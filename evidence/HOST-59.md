# HOST-59 桌面端 UI 多平台源目录 Phase 1 重构

2026-12-28，任务 **HOST-59**（按已批准的整体多端方案执行 Phase 1：将前端源码从 `crates/asend-desktop/assets` 迁出到根目录 `ui/`，按职责拆分桌面 JS/CSS 源文件，单一 manifest 驱动 Node 测试与 Rust 构建期嵌入；增加桌面 HTTP 适配器统一 API 调用/令牌注入；清理旧资源目录、重复图标键、无调用函数与重复 token 头；无协议/数据库/托管 wire/ALPN/依赖改动）。工作区含 HOST-19～HOST-58 未提交改动；未提交、未推送。

## 1. 重构内容

- 新目录：
  - `ui/shared/js/01-dom-dialog.js`（DOM/图标/统一弹窗辅助）；
  - `ui/shared/styles/00-base.css`（reset/base/焦点/skip-link/hidden）；
  - `ui/desktop/js/`：`00-bootstrap.js`、`01-http-client.js`、`02-entry-dialogs.js`、`03-status-preferences.js`、`04-messages-thread.js`、`05-conversation-info.js`、`06-hosting-wizard.js`、`07-devices-directory-relay.js`、`08-inbox-actions-files.js`、`09-files-notifications-settings.js`；
  - `ui/desktop/styles/01-layout.css`～`06-files-settings-hosting.css`；
  - `ui/desktop/index.html`；
  - `ui/manifest.txt`、`ui/loader.mjs`、`ui/README.md`。
- 单一 manifest：
  - `crates/asend-desktop/build.rs` 读取 `ui/manifest.txt` 生成 `OUT_DIR/ui_assets.rs`（每项 `include_str!` + `cargo:rerun-if-changed`，禁止路径逃逸/非法 kind/缺文件）；
  - `crates/asend-desktop/src/assets.rs` 仅通过 `include!(OUT_DIR/ui_assets.rs)` 获取零件并用 `OnceLock` 组合为 `/style.css`/`/app.js`；
  - `ui/loader.mjs` 读取同一 manifest 为 Node 测试组装；所有测试（frontend_contract/layout/v01~v06 lib）改用 `readUiAsset`，基线截图 git ref 仍读取历史路径不变。
- 平台传输适配边界：
  - `ui/desktop/js/01-http-client.js` 提供 `apiRequest(path, options)`，统一注入 `X-Asend-Token` 与 `cache: no-store`；
  - 57 处业务 API 调用全部改为 `apiRequest`，删除调用点重复 `X-Asend-Token` 头；除适配器内部唯一 `fetch` 外 UI 源码无直接 fetch。
- 清理：
  - 删除 `crates/asend-desktop/assets/` 旧目录（旧 app.js/index.html/style.css）；
  - 删除 `DIALOG_ICONS.Pin` 重复键；
  - 删除静态检查确认无调用函数 5 个：`messageBody`、`remoteIdKey`、`conversationCapabilities`、`openNoticeEditorPage`、`renderInbox`。
- 文档：
  - 新增 `docs/adr/ADR-020-ui-multi-platform-source-layout.md`；
  - 更新 `docs/architecture.md` 增加 UI 多平台源码/组装边界；更新 ADR-006 中前端路径引用。
- 架构守卫（46 项）：`desktop_ui_sources_live_in_split_ui_tree_and_are_composed_by_manifest` 校验旧 assets 目录不存在、manifest/loader/build.rs/assets.rs 一致、无硬编码部分列表、1 处 fetch 仅适配器、58 处 `apiRequest`、10 个桌面 JS/1 个共享 JS、ADR 关键约束；原有 UI 业务静态守卫在合并 JS 上继续通过。

## 2. 验证结果

- 基线先测：重构前 `frontend_contract.mjs` 退出 0、`cargo test -p asend-desktop --test snapshot` 9 passed。
- 重构后：
  - `node crates/asend-desktop/tests/frontend_contract.mjs` 退出 **0**（契约/认证头/筛选/偏好/会话/设备/弹窗/焦点全部通过，`contract.log`）；
  - `node crates/asend-desktop/tests/layout.mjs`（真实 Windows Chrome，四视口独立输出 `target/host59-layout`）退出 **0**：`1440/900:78/320/278`、`1180/800:68/283/248`、`1024/768:68/283/248`、`760/700:760/0/0`（`layout.log`）；
  - 真实 Chrome 行为回归：`v03_inbox.mjs` 18 项全 ok、`v04_info.mjs` 41 项全 ok、`v06_files_notifications_settings.mjs` 49 项全 ok（`v03-inbox.log`、`v04-info.log`、`v06.log`）；
  - `cargo test -p asend-desktop --locked --offline` 全部通过（含 9 个 snapshot 测试，`desktop-tests.log`）；
  - `cargo test -p asend-core --test architecture --locked --offline` **46 passed**（`architecture.log`）；
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 全量 `./scripts/ci-check.sh` 退出 **0**：122 个 cargo test result、**460 passed / 0 failed**，脚本自检通过，openspec **127 passed**（`evidence/HOST-59/ci-check.log`、`ci-check.exit`）。

## 3. 边界与后续 Phase

- 本卡仅完成 Phase 1（UI 源目录/组装/HTTP 适配/清理），未实现 `apps/{desktop,web,android,ios}` 平台壳、`crates/asend-api` 共享 DTO 层、`crates/asend-web`、`asend-mobile-ffi`、Web 独立认证/威胁模型、Android/iOS 真机与 Tauri/WebView 宿主；这些保持 `NOT_RUN`，需后续独立任务卡。
- 前端业务仍为共享闭包内的有序部分文件（未切为浏览器 ES module 多入口）；后续引入 Web/移动端时再按 `shared/` 模块边界拆成真正可跨平台复用模块。
- 未修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2/X101、托管远程契约/ALPN/依赖；`reference/` 与 `evidence/UI-GUIDE-01/` 未动。
- 回退：恢复 `crates/asend-desktop/assets/` 原三文件并还原 `assets.rs`/`routes.rs`/测试读取路径，删除 `ui/` 与 `build.rs`/ADR-020/`evidence/HOST-59*`，还原前端清理项与 architecture 守卫；不触碰历史证据或 `evidence/UI-GUIDE-01/`。
