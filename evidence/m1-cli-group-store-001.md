# M0.4da CLI 群成员保存/展示/撤权

- 日期：2026-12-22
- 范围：`m1-cli-group-store`（推进 `m1-node-runtime` 2.2b2b 群管理）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite
- 边界：**仅群成员保存/展示/撤权管理；未实现成员恢复/删除/版本迁移、send-group 自动加载、地址/键持久化、文件、桌面 UI、双机；真实环境 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `group-save`（`--data-dir/--conversation-id/--epoch>0` 默认1/可重复 `--member D:P:E`），输出 `group saved epoch=N members=N`；`group-show` 输出群头与每成员 domain/peer/endpoint/revoked，db 缺失/未找到输出 `group not found` 退出1；`group-revoke`（`--domain/--peer`）输出 `group revoked=<bool>`，未变更退出1；缺参/非法退出2；db 不存在不创建空库。
- `crates/asend-cli/tests/node.rs`：新增保存 epoch2/成员1→展示→撤权→展示 revoked 端到端测试与缺失群退出1断言（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 167 通过（新增 1 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 119 passed, 0 failed |

- `m1-cli-group-store` 已归档并更新主 specs。

## 未测项/限制

- 未测试 epoch 更新/覆盖保存、重复成员/零 subject 拒绝、超长/畸形参数各分支（save_group 核心校验已有）；未测 group-revoke 未变更退出1（仅代码路径）。
- 未实现成员恢复/删除/版本迁移；send-group 仍由命令行指定成员/地址/键，未从 messages.db 自动加载群成员/地址/端点键。
- 未实现文件命令、桌面 UI、真实双机/断电/Windows/NFC/K06/独立实现/ND 证据（NOT_RUN）。

## 回退

- 还原 `crates/asend-cli/src/main.rs`、`crates/asend-cli/tests/node.rs`，删除 `m1-cli-group-store` 归档/证据并还原 `m1-node-runtime/tasks.md` 2.2b2b 与 `WORK.md`。
