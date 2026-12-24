# M0.4ce NodeRuntime 监听器接入业务接受

- 日期：2026-12-22
- 范围：`m1-node-accept`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回 TLS/业务握手测试
- 边界：**仅库级 accept_one 衔接；未接 CLI 身份/绑定配置、accept 调度循环、并发/错误分类/指标、配对流程、桌面/双机验收（NOT_RUN）。**

## 变更文件

- `crates/asend-core/src/runtime.rs`：新增 `NodeRuntime::accept_one(policy, identity, config, expected_remote_pin, revoked, bindings, now)`：无 listener 返回 `BusinessError::Io("listener not bound")`；否则委托既有 `accept_business`，AGREE 后绑定激活逻辑保持原样。
- `crates/asend-core/tests/m0_4_runtime.rs`：新增测试：server runtime `listen` + `accept_one`，client `connect_business` 完成 TLS/Hello/AGREE，双方绑定激活且 peer endpoint 匹配，server shutdown checkpoint 成功；未调用 listen 的 runtime `accept_one` 立即报错（先红灯缺方法）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 156 通过（新增 2 runtime 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 102 passed, 0 failed |

## 未测项与已知限制

- CLI 尚无 domain/peer/trusted 绑定配置，也未启动 accept 循环；节点仍不会自动接受业务连接或运行文件命令。
- 未处理连续 accept、并发上限/拒绝指标、握手错误分类、连接排空、配对/撤权持久化；仅验证单个已批准 peer。
- 未做双机真实网络、断开重连、断电、Windows/NFC/K06、独立实现、M0 复核（NOT_RUN）。
- 回退：还原 `runtime.rs`、`tests/m0_4_runtime.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
