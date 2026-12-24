# M0.4dr 桌面只读 API v1 版本化与分页游标

- 日期：2026-12-22
- 范围：`m1-desktop-v0102-loop` D1.1/D1.2
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；HTTP 环回测试
- 边界：**仅只读分页 API 与错误结构；未实现写动作安全、NodeRuntime 桌面托管、16页投影/动作、真实浏览器/平台证据；相关 D1.3/D1.4 及 D2-D5 仍未完成。**

## 变更文件

- `crates/asend-desktop/src/main.rs`：新增 `/api/v1/snapshot`（保留 `/api/snapshot` 兼容）；查询 `limit`（1..=100，默认50）与 `cursor`（hex偏移）；投递按 target domain/peer、endpoint、message 排序稳定分页；返回 `api_version=1`、`read_only`、`meta`（account_generation/policy_version=null、service_state="unknown"、generated_ms）、counts、deliveries、next_cursor；统一错误 `{error:{code,message}}`（400 INVALID_LIMIT/INVALID_CURSOR、404 NOT_FOUND、405 METHOD_NOT_ALLOWED、500 DB_ERROR）。
- `crates/asend-desktop/assets/app.js`：改调 `/api/v1/snapshot?limit=100`，显示 API 版本，HTTP 错误解析 `error.code`。
- `crates/asend-desktop/tests/snapshot.rs`：两投递分页（limit=1/next_cursor=1）、第二页/next_cursor null、兼容旧路径、非法 limit/cursor 400、404 code、无正文回归。
- `m1-desktop-v0102-loop` D1.1/D1.2 勾选；D1.3/D1.4 与 D2-D5 保持未完成。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 游标为 hex 偏移、基于全量 sanitized_snapshot 排序后切片，非数据库级稳定游标/大规模分页；排序改变会导致跨版本游标漂移。
- 错误码仅当前路径使用；未实现完整错误枚举/重试语义；写动作令牌/Origin/Host/CSRF/防 DNS rebinding 未做（D1.3）。
- 16页读模型/显式动作/NodeRuntime托管/文件/公告/权限/托管/AI UI/真实浏览器/双机/平台验收仍 NOT_RUN。

## 回退

- 还原 `crates/asend-desktop/src/main.rs`、`assets/app.js`、`tests/snapshot.rs`；还原 `m1-desktop-v0102-loop/tasks.md` D1.1/D1.2 与 `WORK.md`；删除本证据。
