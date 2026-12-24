# M0.4bu M1 无头节点 CLI 入口第一片

- 日期：2026-12-22
- 范围：`m1-node-runtime-cli`，`asend-cli node` 生命周期与信号停机
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；asend-cli 新增 tokio 1 依赖（与 core 同 crate/同特征集合，无新外部 crate）；无外部服务
- 边界：**仅无头生命周期入口；未实现网络监听/配对/文件传输/群组命令、配置持久化、桌面原型、双机互传与 r2 回归；真实平台/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-cli/Cargo.toml`：加入 tokio 1（rt-multi-thread/macros/net/io-util/time/sync/signal；与 core 同版本，无新增外部 crate）。
- `crates/asend-cli/src/main.rs`：解析唯一 `node` 子命令；启动 `NodeRuntime::start(RuntimeConfig::default())`；安装 `ShutdownSignalWatcher` 后输出 `asend-node ready concurrency=8 extensions=false public=false uploads=false`；收到信号调用 `runtime.shutdown(now)` 输出 stopped 报告并按 `PlatformExit.code()` 退出；未知/缺失参数 usage 到 stderr 退出 2；启动/信号/停机失败退出 1。
- `crates/asend-cli/tests/node.rs`：新增真实子进程测试：unknown 参数退出 2；node ready 后发送 SIGTERM，断言 stopped 报告与退出码 143（先红灯为 scaffold 输出/退出0）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 142 通过（新增 2 CLI 集成测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 92 passed, 0 failed |

## 未测项与已知限制

- 未实现网络监听/发现循环接入/配对/文件与群组命令、配置持久化；CLI 目前仅启动核心并优雅停机。
- 未做双机互传、r2 全回归、桌面原型或扩展启用；M1 节点运行时阶段验收未完成。
- `asend-cli` 未在 Windows 实机运行；SIGTERM 退出码 143 为 Unix 结果。
- 真实断电、双机、Windows/NFC/K06、独立实现、M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/Cargo.toml`、`main.rs`，删除 `tests/node.rs`、本变更/证据，还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
