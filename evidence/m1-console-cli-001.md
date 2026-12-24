# M0.4df Console 本地只读脱敏诊断 CLI

- 日期：2026-12-22
- 范围：`m1-console-cli`（推进 `m1-console-telemetry` 2.2 辅助流程原型）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite
- 边界：**仅本地只读诊断辅助流程；未实现 UI/Web/移动宿主、策略/账号/服务状态模型、导出保留清理、权限/撤权视图、上传/远端控制；真实宿主证据 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `console --data-dir DIR`（仅该参数，缺参/非法退出2）；db 不存在不创建空库并退出1，打开/读取失败 `asend-console failed` 退出1；使用 `MessageStore::counts`/`sanitized_snapshot` 输出 `console messages=N deliveries=N receipt_evidence=N` 与每投递 `delivery message=<hex> state=<Debug> result=<n|none> endpoint=<hex> target_domain=<hex> target_peer=<hex>`；不输出正文；`run_console` 使用 `&Path` 避免 clippy ptr_arg（首次 clippy 报错后修正）。
- `crates/asend-cli/tests/node.rs`：新增 Queued 投递元数据/不含正文测试与空目录无 db 退出1测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（修正 &Path 后） |
| `openspec validate --all --strict --no-interactive` | 0 | 120 passed, 0 failed |

- 最新测试总数：**168 通过**；`m1-console-cli` 已归档并更新主 specs。

## 未测项/限制

- 仅输出 counts/delivery 元数据；无策略版本/账号代次/服务状态/公告修订/操作轨迹字段。
- 未做权限/撤权/导出授权/保留清理；SQLite 通过 MessageStore::open 打开，不是文件系统只读锁。
- 未做桌面/移动宿主 UI、跨端真实证据、2.3 负向测试、2.4 真实宿主/模型证据、3.1 联合验收（NOT_RUN）。

## 回退

- 还原 `crates/asend-cli/src/main.rs`、`crates/asend-cli/tests/node.rs`，删除 `m1-console-cli` 归档/证据并还原 `m1-console-telemetry/tasks.md` 2.2 与 `WORK.md`。
