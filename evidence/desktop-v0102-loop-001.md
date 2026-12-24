# M0.4dq V0.10.2 桌面端前后端闭环规划与只读桥接切片

- 日期：2026-12-22
- 范围：`m1-desktop-v0102-loop` D0（计划映射 + 首个只读 HTTP/静态前端闭环）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；新增 workspace 内依赖 tokio/serde_json（均已在 Cargo.lock，无新外部 crate）；HTTP 环回测试
- 边界：**仅只读快照桥接与静态前端壳；未实现完整 16 页 UI、写动作、剪贴板、通知、公告、权限、文件、托管/治理、NodeRuntime 桌面托管、Tauri/WebView、真实浏览器/双机/平台验收；相关项 NOT_RUN。**

## 规划产出

- `docs/asend_V0.10.2_桌面端_闭环开发计划.md`：将原型/PDF 16 页（INBOX/DIRECTORY/CONNECT/DEVICES/SEND/RECEIVE/SYNC/ALERTS/AUDIO/NOTICES/MEMBERS/FILES/ASSISTANT/HOSTING/RECOVERY/HANDOFF）映射到当前核心/CLI/Desktop 能力和缺口，拆分为 D0 桥接、D1 版本化 API、D2 只读投影、D3 显式动作、D4 NodeRuntime/跨端、D5 安全/可访问性/验收，明确纵向实施顺序与“不模拟成功/不以截图当证据”边界。
- `openspec/changes/m1-desktop-v0102-loop/`：活跃变更；D0.1-D0.4 已勾选，D1-D5 保持未完成。

## 本次实现

- `crates/asend-desktop/src/main.rs`：新增 `serve --data-dir DIR [--bind ADDR]`；仅允许 loopback 绑定（非 loopback 退出2）；静态 `/`、`/style.css`、`/app.js`；`GET /api/snapshot` 复用核心 `read_snapshot`，返回计数与投递公开元数据（无正文/原始路径/密钥）；CSP/nosniff/no-store；404/405/500 JSON；保留既有 `--data-dir` 只读 CLI 模式。
- `crates/asend-desktop/assets/{index.html,style.css,app.js}`：最小桌面壳（78/320 布局基准、原型色彩），显式刷新按钮从同源 `/api/snapshot` 渲染计数/投递元数据与连接/错误态，仅用 `textContent`，无外部资源/无剪贴板/无写操作。
- `crates/asend-desktop/Cargo.toml`：增加 workspace 既有依赖 `tokio`（rt-multi-thread/macros/net/io-util/time）与 `serde_json`；无新外部 crate。
- 测试 `desktop_serve_exposes_loopback_snapshot_api_and_static_ui`：API JSON（read_only/counts/deliveries/Queued/result null/无正文）、静态资源/JS/style、CSP、404、非 loopback 拒绝；既有 desktop 快照测试回归。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过（新增 1 desktop serve 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 未运行真实浏览器/headless 浏览器；前端 fetch/render 仅通过静态资源与 API 分离测试，未执行 DOM 渲染/无障碍/键盘交互验证。
- 无写动作/本地会话令牌/Origin/Host/CSRF/防 DNS rebinding；当前 GET-only 且无 CORS 头，仍非完整桌面安全边界；后续 D1/D5 必须补。
- 16 页其余投影/动作、NodeRuntime 桌面托管、Tauri/WebView、文件/公告/权限/托管/恢复/AI UI、通知/剪贴板/声音平台适配均未实现（NOT_RUN）；模拟/静态页不得作为双机/平台证据。

## 回退

- 删除 `docs/asend_V0.10.2_桌面端_闭环开发计划.md` 与 `openspec/changes/m1-desktop-v0102-loop/`；还原 `crates/asend-desktop` 的 serve 路径/资源/依赖与测试；还原 `m1-desktop-prototype/tasks.md` 2.2 备注与 `WORK.md` 该卡记录；删除本证据。
