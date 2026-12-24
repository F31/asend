# M0.4ao 停机资源回收与退出超时

- 日期：2026-12-22
- 范围：K03 停机跟踪句柄/定时器、正常完成要求归还、期限超时强制停止
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**平台进程信号钩子、实际 OS fd/timer 绑定、进程退出集成、在途取消、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/load.rs`：ShutdownController 新增 handles/timers/deadline 与 acquire/release；`begin_shutdown_at(now, timeout)`、`finish_shutdown_at(now)`；正常完成要求 checkpoint 且资源归零；超时强制清零资源并返回 `timed_out=true`；ShutdownReport 增加 `timed_out`；LoadControl 暴露对应方法。
- `crates/asend-core/tests/m0_4_load.rs`：新增 `shutdown_reclaims_resources_and_enforces_timeout`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 104 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 53 passed, 0 failed |

## 未测项与已知限制

- 仅计数模型，未绑定实际文件描述符/OS 定时器；调用方需显式 acquire/release。
- 未接入进程信号处理（SIGINT/SIGTERM）与 CLI/平台退出流程；核心仍无界面/平台依赖。
- 超时强停直接将资源计数清零，不会实际关闭第三方句柄；调用方需在超时后自行强制释放。
- `finish_shutdown()` 无时钟版本忽略 deadline，但仍拒绝未归还资源。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 load 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
