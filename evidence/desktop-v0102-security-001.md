# M0.4ds 桌面写动作安全边界（D1.3）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D1.3a（D1.3b 写动作权限复核待 D3 动作端点）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 依赖：`asend-desktop` 直接使用工作区已锁定的 `getrandom 0.3`（MIT/Apache-2.0，默认特性，CSPRNG 生成会话令牌，无新增外部包/锁文件版本）；无新增网络/存储依赖。
- 边界：**仅本机 loopback HTTP 安全门禁与新错误码；尚无写动作路由；未做 HTTPS/真实浏览器渗透/跨平台打包验收。**

## 变更

- `crates/asend-desktop/src/main.rs`：
  - `serve` 启动生成 32 字节随机会话令牌（64 hex），同源 `index.html` 注入 `<meta name="asend-token">`；不写日志。
  - 所有请求校验 `Host` 必须为本机 loopback 地址+端口（或 `localhost:端口`），防 DNS rebinding 读取令牌；存在 `Origin` 时必须同源。
  - `/api/snapshot`、`/api/v1/snapshot` 要求 `X-Asend-Token` 有效（常量时间比较）；非 GET 方法还要求同源 Origin，当前无写路由，通过认证后返回 405 `METHOD_NOT_ALLOWED`（未来写路由必须复用该校验链）。
  - 新错误码：401 `UNAUTHORIZED`、403 `INVALID_HOST`、403 `INVALID_ORIGIN`。
- `assets/index.html` / `assets/app.js`：注入令牌 meta，快照请求携带 `X-Asend-Token`。
- `tests/snapshot.rs`：验证缺/错令牌 401、坏 Host 403 且不回显令牌、坏 Origin 403、合法 Origin 读取 200、POST 缺令牌/缺 Origin/合法后 405、API 响应不含令牌/正文。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 无真实写动作端点；写路由未实现，因此只能验证门禁拒绝行为，未验证真实写入授权/幂等/审计/权限复核（D1.3b 保持未完成）。
- 令牌随同源 HTML 下发，页面存活期间固定；未做轮换/吊销/多会话/退出；本机其他同用户进程可读取页面（本地桌面应用常规边界）。
- 仅 HTTP loopback；未验证 HTTPS/反向代理/真实浏览器 DNS rebinding 攻击与 CSP 实测/平台 WebView。
- 16 页投影/显式动作/NodeRuntime 桌面托管/真实双机/平台验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,Cargo.toml}` 与 `Cargo.lock` 中 desktop 依赖项；还原 `m1-desktop-v0102-loop/tasks.md` D1.3 与 `WORK.md`；删除本证据。
