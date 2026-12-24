# M0.4ck CLI 发送文本 Envelope 并等待回执

- 日期：2026-12-22
- 范围：`m1-cli-send-envelope`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS/SQLite 端到端
- 边界：**仅单条文本消息在线发送；未实现 outbound 队列/重试/离线发送/Receipt 应用、文件与群组、多收件人、配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `send` 子命令及参数解析（`--data-dir/--addr/--domain/--peer/--trust/--to-domain/--to-peer/--text`；缺参、非法值、重复 `--trust` 输出错误与 usage 退出2）；身份加载/生成、注册服务端 pending 绑定、`connect_business`（基础能力）、构造 delivery=3 text/plain Envelope（16字节非零 message/conversation id、TTL 60s、target 为 Subject target_bytes）；发送并等待同 message_id Receipt，成功打印 `sent message=<hex> result=<n> endpoint=<hex>`（不含正文），失败退出1。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：节点运行中执行 `send` 子进程，断言成功输出 result=2 与 server endpoint，节点打印 accepted 与新入库 `envelope duplicate=false count=2 receipt=true`；更新重启去重断言 count=2；新增缺参 `send` 退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 159 通过（新增 1 缺参测试；端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 108 passed, 0 failed |

## 未测项与已知限制

- 无 outbound 持久化队列/重试/超时重发/离线发送/Receipt 应用到发送方存储；CLI 只等单次 Receipt。
- message/conversation id 由时间纳秒/进程ID/tag 混成，不是密码学随机令牌；高并发同纳秒碰撞风险未测。
- 仅支持单服务端 trust、单收件人、text/plain、delivery=3、TTL 60s；未处理其他 Receipt result 语义/拒绝 Envelope。
- 未做配对流程/文件/群组/双机/断电/Windows/NFC/K06/独立实现/M0 复核（NOT_RUN）。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
