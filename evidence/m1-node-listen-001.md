# M0.4cd M1 node 监听端口绑定与停机关闭

- 日期：2026-12-22
- 范围：`m1-node-listen`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回 TCP 绑定测试
- 边界：**仅绑定/关闭监听端口，未接入 TLS accept 循环/配对/业务握手/绑定存储/mDNS 公告/连接排空；双机真实网络、真实环境、Windows 验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/runtime.rs`：`NodeRuntime` 持有可选 Tokio `TcpListener`；新增 `listen(addr)`（经 `bind_business_listener`/`ProviderPolicy::default` 绑定并返回 `local_addr`）与 `local_addr()`；`shutdown` 开头先丢弃 listener 再停采样/加载。
- `crates/asend-cli/src/main.rs`：新增 `--listen ADDR`（SocketAddr，端口0取临时端口）；非法参数退出2；绑定失败 `asend-node listen failed` 退出1且不打印 ready；ready 行追加实际 `listen=IP:PORT`。
- `crates/asend-cli/tests/node.rs`：新增绑定/连接/SIGTERM 143/关闭后拒连测试（先红灯），非法 `--listen` 纳入退出2测试。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 154 通过（新增 1 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 101 passed, 0 failed |

## 未测项与已知限制

- 未调用 accept/TLS 握手/配对/业务业务循环；连接仅验证内核 TCP 握手，随后无应用处理。
- 未接入 BindingStore 持久化、身份目录绑定、mDNS 公告、已有连接排空/拒绝计数；shutdown 直接丢弃 listener。
- 只测 IPv4 环回临时端口；未测固定端口冲突错误、IPv6、权限不足、SYN backlog 满；真实双机/网络/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 `runtime.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
