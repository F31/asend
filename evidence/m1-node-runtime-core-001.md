# M0.4bt M1 节点运行时核心生命周期骨架

- 日期：2026-12-22
- 范围：`m1-node-runtime-core`，无头/桌面共享核心第一片
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**不含桌面原型、CLI 网络入口、双机互传、r2 全回归、扩展启用、公网/默认上传；真实平台/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/runtime.rs`：新增 `RuntimeConfig`（默认 concurrency=8、sample_interval=1s、shutdown_timeout=5s、extensions_enabled/auto_public/contribute_uploads 均 false；零并发/零采样/零超时返回 InvalidSize）；`NodeRuntime::start` 创建 LoadControl + TrafficScheduler + PressureSamplerTask；暴露 `config()`/`load()`/`scheduler()`；`shutdown(now)` 停止采样、begin_shutdown_at、pause_queued_on_shutdown、save_checkpoint、finish_shutdown_at。
- `crates/asend-core/src/lib.rs`：导出 `pub mod runtime`。
- `crates/asend-core/tests/m0_4_runtime.rs`：新增默认安全开关/无效配置拒绝与启动/停机暂停队列、预算归还、Stopped 拒绝提交 2 个测试（先红灯缺模块）。
- `openspec/changes/m1-node-runtime/tasks.md`：2.2 标注共享骨架已落地，但桌面/无头入口与双机验收仍未完成。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 140 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 91 passed, 0 failed |

## 未测项与已知限制

- 未实现无头 CLI 入口/网络监听/配对/传输入口/桌面原型；`m1-node-runtime` 阶段验收未完成。
- `ShutdownReport.paused_unfinished` 仍只统计 LoadControl 队列；调度器暂停数由 `scheduler.stats().paused_on_shutdown` 单独观察，未伪造合并值。
- extensions/public/upload 目前只是默认 false 的配置字段，未实现对应功能或强制阻止路径。
- 真实双机、断电、Windows/NFC/K06、独立实现、M0 复核 NOT_RUN。
- 回退：删除 `runtime.rs`、`tests/m0_4_runtime.rs` 与本变更/证据，还原 `lib.rs`、`m1-node-runtime/tasks.md` 与 `WORK.md`。
