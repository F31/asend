# M0.4cf 无头 node CLI 主体/信任配置与业务接受

- 日期：2026-12-22
- 范围：`m1-node-cli-accept`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS 业务握手测试
- 边界：**未实现配对码流程、信任绑定持久化/动态增加/撤权、并发 accept/连接排空/拒绝指标、文件与群组命令、桌面与双机验收（NOT_RUN）。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `--domain HEX`、`--peer HEX`（16字节，成对且需 --data-dir/--listen）、可重复 `--trust DOMAIN:PEER:ENDPOINT`（16/16/32字节）；无效十六进制/缺值/孤立 --trust 退出2。接受模式构造基础能力 BusinessConfig、内存 active 绑定（register_pending + activate_after_agree）、ready 追加 `accept=on trusted=N`；pinned 信号 future 与 `runtime.accept_one` select 循环；成功打印公开 `asend-node accepted peer=<64hex>` 后丢弃连接，失败打印并继续；SIGTERM 仍退出143并输出 stopped。
- `crates/asend-cli/tests/node.rs`：新增端到端测试（先生成并读取身份 endpoint、再启动信任节点、客户端 connect_business 握手、断言 accepted peer、SIGTERM）；非法 domain/peer/trust 纳入退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 157 通过（新增 1 CLI 端到端测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 103 passed, 0 failed |

## 未测项与已知限制

- 绑定仅在进程内存构造，重启丢失；无配对码/动态信任/撤权持久化/多对端会话调度。
- 接受成功后立即丢弃连接，未实现业务消息收发/文件/群组命令；错误只打印并继续，无并发限制/拒绝指标/连接排空。
- 未做双机真实网络、断开重连、断电、Windows/NFC/K06、独立实现、M0 复核（NOT_RUN）。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
