# M0.4cn CLI send 有限重试

- 日期：2026-12-22
- 范围：`m1-send-retry`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS 测试
- 边界：**仅同步有限次连接/发送/回执重试；未实现后台重试队列/退避抖动/Unknown 超时/取消/幂等冲突/多收件人/群组/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：`send` 新增 `--retries N`（0..=100，默认 0）与 `--retry-delay-ms N`（默认 100ms），非法 retries 退出2；总尝试次数 N+1；每次尝试新建业务连接、发送同一 Envelope、接收并匹配同 message_id Receipt；连接/发送/回执失败打印含 `attempt=i/total` 的错误并在剩余尝试前 sleep；本地存储 prepare/apply 失败不重试；成功保持原 `state=delivered` 输出与持久化；全部失败退出1且 outbound 保持 Queued。
- `crates/asend-cli/tests/node.rs`：连接失败测试增加 `--retries 2 --retry-delay-ms 1`，断言 stderr 含 `attempt=1/3` 与 `attempt=3/3` 且 Queued；缺参测试增加 `--retries 101` 退出2（先红灯未知 flag）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 111 passed, 0 failed |

## 未测项与已知限制

- 仅连接拒绝路径验证三次尝试；成功重试（先用关闭端口后服务恢复）未单独构造测试；与固定 ID 幂等重试链路联动未测。
- 无后台重试/队列扫描/退避抖动/TimeoutUnknown/取消/多收件人；重试共用原 Envelope/IDs，不重新生成。
- 重试期间每次新建连接但复用同一 BindingStore；绑定状态变化在失败握手路径未单独断言。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
