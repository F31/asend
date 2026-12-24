# M0.4cv CLI pair 配对码交换与 pending 绑定持久化

- 日期：2026-12-22
- 范围：`m1-cli-pair`（推进 `m1-node-runtime` 2.2b 配对部分）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 双子进程 + 环回 TLS
- 边界：**仅最小配对码 CLI 流程；未实现图形确认/取消交互/超时重试/二维码/多连接窗口/业务 AGREE 自动激活/文件群组/双机；真实环境 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `pair` 子命令及参数解析（`--data-dir/--domain/--peer` + `--listen`/`--addr` 二选一，缺参/互斥/非法退出2）；加载/生成身份、加载 bindings.json（损坏退出1）；`PAIR_ALPN` TLS 监听/连接（`accept_pairing`/`connect_pairing`），server 打印 `asend-pair listening addr=...`；`start` 后双方打印 `asend-pair local_code=<PairCode>`，从 stdin 读远端 code 并 `confirm(1)`；仅 `Confirmed` 后 `register_pending_if_confirmed`（300s）并保存 bindings.json，输出 `asend-pair confirmed peer=<64hex> bindings=N`。
- `crates/asend-cli/tests/node.rs`：新增双子进程配对端到端测试（互换 PairCode，断言退出0、confirmed peer/bindings=1、双方 bindings.json 中对方 endpoint 为 Pending）与缺参 pair 退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 164 通过（新增 2 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 115 passed, 0 failed |

## 未测项与已知限制

- 未测试 PairCode 不匹配/远端取消的 CLI 交互路径（核心 pairing 测试已有 code/decision 错误覆盖）；未做超时自动关闭/重连/多连接配对窗口。
- 配对后绑定为 Pending，仍需后续业务连接 AGREE 激活；CLI 未自动升级为 active。
- 配对 TLS 不预设 remote pin/撤销列表，依赖人工比对 PairCode；二维码/图形 UI 未做。
- 未接 node 同进程配对窗口；pair 与 node accept 共享 bindings.json 仅通过相同目录文件，未同时运行并发保护。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更归档及证据并还原 `m1-node-runtime/tasks.md` 2.2b 与 `WORK.md`。
