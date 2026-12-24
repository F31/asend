# M0.4cx 无头/桌面共享核心会话处理

- 日期：2026-12-22
- 范围：`m1-node-core-handler`（推进 `m1-node-runtime` 2.2b2）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；既有 CLI 集成测试回归
- 边界：**仅抽取会话消息处理到核心；文件/群组业务命令、桌面 UI、真实双机与真实环境验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/node.rs`（新增）与 `lib.rs` 导出：`handle_message(&mut BusinessConnection, Message, &MessageStore, local, local_endpoint, origin, now_ms)` 返回 `NodeSessionEvent`/`NodeSessionError`；Ping/Pong 事件；Envelope 落库/去重/Receipt；可识别错误 Expired=4、拒绝=3 回执；内部存储错误；未知消息 Unsupported；发送失败 Connection。
- `crates/asend-cli/src/main.rs`：`serve_connection` 改调用核心处理，仅保留日志、连接关闭/停机/退出编排；删除重复的 Envelope 存储/回执/拒绝逻辑。
- 任务拆分：`2.2b2`→`2.2b2a`（共用核心会话处理，已勾选）+ `2.2b2b`（文件/群组命令、桌面 UI 剩余、真实双机，未完成）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 164 通过（15 个 CLI 测试含全部既有端到端路径） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 116 passed, 0 failed |

- `m1-node-runtime` 任务推进到 **8/11**；`m1-node-core-handler` 已归档并更新主 specs。

## 未测项/限制

- 核心 `Unsupported` 分支未单独断言（CLI 既有行为仍打印 unsupported 并结束）；`NodeSessionError` 格式化分支未逐项单测。
- 未迁移 accept/listen/配对/发送编排到核心（仍为 CLI 编排）；桌面 UI/共享入口剩余未做。
- 文件/群组业务命令、真实双机/断电/Windows/NFC/K06/独立实现/ND01/02/41 仍 NOT_RUN。

## 回退

- 删除 `crates/asend-core/src/node.rs` 与 `lib.rs` 导出，还原 `crates/asend-cli/src/main.rs` serve_connection，删除本变更归档/证据并还原 `m1-node-runtime/tasks.md` 2.2b2 与 `WORK.md`。
