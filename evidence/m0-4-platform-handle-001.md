# M0.4bs 本机 OS 句柄绑定与信号退出原因/退出码

- 日期：2026-12-22
- 范围：backlog 1.4b2a，当前平台（Unix）OS 句柄 RAII 绑定与信号原因/退出码
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**Windows 实机信号、退出码与句柄绑定（1.4b2b）NOT_RUN；SIGHUP、真实进程 exit() 集成、断电/双机/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/platform.rs`：新增 `OwnedOsHandle`/`RawOsHandle`（Unix `OwnedFd`/`RawFd`，Windows `OwnedHandle`/`RawHandle` cfg）；`PlatformExit{Normal,Interrupt,Terminate,CtrlC}` 退出码 `0/130/143`；`ShutdownHandle::bind(load, handle)` 获取真实 OS 句柄并 acquire_handle，Drop 关闭句柄并 release_handle；停止中绑定返回 Busy。
- `crates/asend-core/src/signals.rs`：`ShutdownSignalWatcher::wait_with_exit()` 返回触发原因（Unix select interrupt/terminate/ctrl_c）并触发 Stopping；旧 `wait()` 保持兼容。
- `crates/asend-core/src/load.rs`：LoadControl 暴露 `handles()`/`timers()` 只读计数。
- `crates/asend-core/src/lib.rs`：导出 `pub mod platform`。
- `crates/asend-core/tests/m0_4_platform_handle.rs`：退出码约定与 Unix 真实 OwnedFd 绑定/raw_handle/Drop 释放/Stopping 拒绝测试（先红灯缺模块/方法）。
- `crates/asend-core/tests/m0_4_shutdown_signal.rs`：改 wait_with_exit 并断言 SIGTERM 返回 Terminate/143。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 138 通过（新增 2 测试；信号测试更新断言） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 90 passed, 0 failed |

## 未测项与已知限制

- Windows 实机未运行：`cfg(windows)` 的 OwnedHandle 路径未编译/未测试，Windows 控制台信号与退出码未验证（1.4b2b NOT_RUN）。
- 退出码为 Unix 常规约定（CtrlC 与 Interrupt 同为 130）；未实现完整进程退出调用，仅返回原因/码。
- 未处理 SIGHUP、信号重复到达或信号与超时强停交错。
- 真实断电、双机、NFC、K06、独立实现、M0 复核 NOT_RUN。
- 回退：删除 `platform.rs`、`tests/m0_4_platform_handle.rs`、本变更/证据，并还原 `signals.rs`、`load.rs`、`lib.rs`、`m0_4_shutdown_signal.rs`、`WORK.md` 与 backlog 勾选。
