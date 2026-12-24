# M0.4bc 进程停机信号监听

- 日期：2026-12-22
- 范围：OS 信号监听触发 LoadControl.begin_shutdown_at，Unix 实测
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；新增 tokio `signal` feature（传递依赖 signal-hook-registry 1.4.9，MIT/Apache-2.0，Unix 平台；默认特性未启用其他 Tokio 功能）；无外部服务
- 边界：**Windows 实机信号未验证；SIGHUP、平台退出码/句柄注销、真实断电、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/signals.rs`（新）：`ShutdownSignalWatcher::install(load, timeout)` 同步注册 Unix SIGINT/SIGTERM 或非 Unix ctrl_c；`wait()` 收到信号后调用 `begin_shutdown_at(SystemTime::now(), timeout)`；`SignalError::{Io,Load}`。
- `crates/asend-core/src/lib.rs`：导出 `signals`。
- `crates/asend-core/Cargo.toml`：tokio 启用 `signal` feature。
- `crates/asend-core/tests/m0_4_shutdown_signal.rs`（新）：Unix 测试安装 watcher 后向当前进程发送 SIGTERM，等待 watcher 完成并断言 Lifecycle::Stopping。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 113 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 66 passed, 0 failed |

## 未测项与已知限制

- 仅在 Linux 测试 SIGTERM；SIGINT 与非 Unix ctrl_c 分支未在对应平台实测。
- 仅触发 begin_shutdown_at 进入 Stopping；未集成实际服务循环、退出码、平台句柄注销/实际 fd 释放。
- 测试用外部 `kill` 命令向当前测试进程发送信号；依赖 Unix 环境与进程信号权限。
- SIGHUP/其他终止信号未监听；重复信号未合并处理。
- 新增 tokio signal feature 带入 signal-hook-registry 传递依赖；已记录用途/平台/许可证评估。
- 真实断电/双机/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 Cargo.toml/lib.rs/signals.rs 与测试，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
