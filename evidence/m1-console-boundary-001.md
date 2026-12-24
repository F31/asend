# M0.4dg console 边界失败测试与任务拆分

- 日期：2026-12-22
- 范围：`m1-console-boundary`（推进 `m1-console-telemetry` 2.3a）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite
- 边界：**仅边界失败测试；未实现权限/撤权/离线恢复产品模型、UI、真实宿主证据；相关项 NOT_RUN。**

## 变更文件

- `crates/asend-cli/tests/node.rs`：新增测试：messages.db 写非法字节后 `console` 退出1、stderr 含 `asend-console failed`、stdout 为空且原文件字节不变；`console --unknown` 退出2并含 usage。
- 任务拆分：`m1-console-telemetry` 2.3 → 2.3a 边界失败负向测试（已勾选）+ 2.3b 权限/撤权/离线恢复负向测试（产品模型未实现，未勾选）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过（首次因测试断言换行失败，`cargo fmt` 修正后通过） |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 169 通过（新增 1 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 121 passed, 0 failed |

- `m1-console-telemetry` 任务进度 **5/8**；`m1-console-boundary` 已归档并更新主 specs。

## 未测项/限制

- 仅两个边界路径；未实现权限/撤权/离线恢复/访问控制/导出授权；未做 SQLite 文件系统只读锁。
- 未实现 UI/Web/移动宿主与策略/账号/服务状态模型；2.4 真实宿主证据、3.1 联合验收 NOT_RUN。
- 首次 fmt 检查失败为格式问题，已修正；无功能失败。

## 回退

- 移除新增测试，删除 `m1-console-boundary` 归档/证据并还原 `m1-console-telemetry/tasks.md` 2.3 与 `WORK.md`。
