# M0.4dm 核心只读脱敏快照接口

- 日期：2026-12-22
- 范围：`m1-core-snapshot`（支撑 console/desktop 只读接口）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；既有 CLI 集成测试回归
- 边界：**仅抽取只读脱敏快照到核心；未实现分页/游标/订阅、策略/账号/服务状态、权限/撤权视图、桌面/移动 UI；真实宿主验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/node.rs`：新增 `NodeSnapshot { counts, deliveries }` 与 `read_snapshot(&MessageStore)`，复用 `StoreCounts`/`DeliverySnapshot`（经 counts/sanitized_snapshot）。
- `crates/asend-cli/src/main.rs`：`run_console` 改调用核心 `read_snapshot`，输出格式/错误处理不变。
- 更新 `m1-console-telemetry` 2.2、`m1-desktop-prototype` 2.2 备注；`m1-core-snapshot` 已归档并更新主 specs。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 169 通过（console 正常/缺失/损坏/参数路径回归） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 122 passed, 0 failed |

## 未测项/限制

- 非分页/游标/订阅接口，返回全量 sanitized_snapshot；无策略/账号代次/服务状态/公告修订/操作轨迹模型。
- 未实现权限/撤权/导出授权/保留清理/只读文件锁；未实现桌面/移动 UI 或显式辅助流程；真实宿主证据、2.4/3.1 等 NOT_RUN。

## 回退

- 还原 `crates/asend-core/src/node.rs`、`crates/asend-cli/src/main.rs`，删除 `m1-core-snapshot` 归档/证据并还原 console/desktop tasks 与 `WORK.md`。
