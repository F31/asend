# ADR-020 UI 多平台源码布局与桌面资源组装边界（HOST-59）

- 日期：2026-12-28
- 状态：已采纳（Phase 1 落地：前端源码从 `asend-desktop` crate 移出到仓库根 `ui/`，拆分按职责源文件，单一 manifest + 构建期嵌入；清理桌面旧资源目录、重复图标键、无用函数与重复 token 头；后续 Web/移动端按 `ui/shared` + 平台适配器/壳扩展）
- 范围：桌面端前端源码目录、Rust `asend-desktop` 资源组装与路由、测试读取路径与架构守护；不修改核心协议、数据库 schema、托管 wire/ALPN、CLI 行为
- 关联：`docs/asend_V0.10.2_桌面端_闭环开发计划.md`、`openspec/changes/m1-desktop-prototype/platform-review.md`、HOST-07、HOST-16、UI-GUIDE-FINAL-01、HOST-59

## 背景

当前桌面端是单个 `crates/asend-desktop/assets/{index.html,style.css,app.js}` 静态应用，`app.js` 约 6469 行单文件。它适合本地桌面 MVP，但后续要增加 Web、Android、iOS 时：

- 前端资源耦合在 `asend-desktop` crate，无法共享或独立演进；
- 单文件脚本混杂 DOM、弹窗、消息、设备、文件、通知、托管等职责；
- 每个 API 调用手写 `fetch` 与 `X-Asend-Token`，平台认证/传输不可替换；
- 旧资源目录与硬编码路径在多处重复。

## 决定

1. **根目录 `ui/` 作为前端源码树**
   - `ui/shared/js`：平台无关 DOM/弹窗辅助，未来共享组件/状态/API 模块放此；
   - `ui/shared/styles`：设计基础/共享样式；
   - `ui/desktop/js`：桌面端按职责拆分的源文件（启动/HTTP 适配/DOM/入口弹窗/状态偏好/消息/会话信息/托管向导/设备目录接力/收件箱动作文件/文件通知设置）；
   - `ui/desktop/styles`：桌面布局与页面样式；
   - `ui/desktop/index.html`：桌面 HTML 壳。
2. **单一 manifest 与组装**
   - `ui/manifest.txt` 是唯一有序资源清单；
   - `ui/loader.mjs` 读取 manifest 组装供 Node 浏览器测试使用；
   - `crates/asend-desktop/build.rs` 读取同一 manifest，生成 OUT_DIR 的 `ui_assets.rs`（`include_str!`），`src/assets.rs` 仅保留 `OnceLock` 组装函数；
   - 路由仍输出一个 `/app.js` 与一个 `/style.css`，不改变浏览器运行时资源路径；不在 Rust crate 内保留第二份前端资产。
3. **平台传输适配边界**
   - 桌面 HTTP 调用统一经 `ui/desktop/js/01-http-client.js::apiRequest`，集中注入 `X-Asend-Token` 与 `cache: no-store`；
   - 源模块不直接调用 `fetch`，不重复手写 token 头；后续 Web/移动端应提供各自的 transport/auth 适配器，不复用桌面 loopback 令牌模型。
4. **清理**
   - 删除 `crates/asend-desktop/assets/` 旧目录与路径引用；
   - 删除重复的 `DIALOG_ICONS.Pin` 键和 5 个无调用函数（`messageBody`/`remoteIdKey`/`conversationCapabilities`/`openNoticeEditorPage`/`renderInbox`）；
   - 删除各调用点重复 `X-Asend-Token` 头（由 HTTP 适配器统一注入）。
5. **未来扩展边界（本卡未实现，保持 NOT_RUN）**
   - `apps/desktop`、`apps/web`、`apps/android`、`apps/ios` 原生壳、`crates/asend-api` 共享 DTO 层、Web 服务端认证/威胁模型、移动 FFI/真机后台能力均需后续独立卡；本卡不引入 Tauri/Android/iOS 依赖。
   - 不修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2/X101、托管远程契约或证据历史。

## 验证结果

- 前端契约 `frontend_contract.mjs` 退出 0；真实 Chrome `layout.mjs` 四视口断言通过（1440/1180/1024/760）；V03/V04/V06 行为测试通过；`cargo test -p asend-desktop` 全量通过（9 snapshot 等）。
- architecture 46 项通过：校验 `ui/manifest.txt`/`loader.mjs`/`build.rs`/`assets.rs`、无旧 `crates/asend-desktop/assets`、无硬编码部分列表、仅 1 处 `fetch` 在 HTTP 适配器、API 调用 58 处均经 `apiRequest`、资源按 manifest 组装。
- 证据：`evidence/HOST-59.md`、`evidence/HOST-59/`；全量 `ci-check` 结果见证据补记。

## 可逆退出

删除本 ADR、`evidence/HOST-59*` 与 architecture 测试中的 `desktop_ui_sources_live_in_split_ui_tree_and_are_composed_by_manifest`；将 `ui/` 资源合并回 `crates/asend-desktop/assets/` 并还原 `assets.rs`/`routes.rs`/测试路径；删除 `build.rs`、`ui/loader.mjs`/`manifest.txt`，还原前端清理项；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。
