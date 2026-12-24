# M0.4do 桌面最小只读辅助流程原型

- 日期：2026-12-22
- 范围：`m1-desktop-helper`（推进 `m1-desktop-prototype` 2.2）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；新增 workspace crate，无新增外部依赖；CLI 子进程 + SQLite
- 边界：**仅显式触发的只读快照辅助流程；未实现 Tauri/WebView GUI、动作接口、权限/撤权视图、平台打包/无障碍、真实桌面证据；2.3/2.4/3.1 NOT_RUN。**

## 变更文件

- `crates/asend-desktop/`（新增 workspace 成员，仅依赖 `asend-core`）：`asend-desktop --data-dir DIR` 显式启动；db 缺失/打开失败 `asend-desktop failed` 退出1且不创建空库；复用 `node::read_snapshot` 输出 snapshot 计数与 delivery message/state/result/endpoint/target 元数据，不输出正文；非法参数 usage 退出2。
- `Cargo.toml`/`Cargo.lock`：加入 asend-desktop。
- `crates/asend-desktop/tests/snapshot.rs`：新增 Queued 投递元数据/不含正文、非法参数退出2、无 db 退出1测试。
- `m1-desktop-prototype` 2.2 勾选（仅辅助流程原型）；进度 **4/7**；`m1-desktop-helper` 已归档并更新主 specs。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 173 通过（新增 1 desktop 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 124 passed, 0 failed |

## 未测项/限制

- 不是 Tauri/WebView 桌面 GUI；无双栏/操作句柄/危险操作目标提示/账号切换清理/键盘与无障碍；不满足真实桌面验收。
- 只读元数据不含策略/账号/服务状态/权限撤权视图；无动作接口，不能发送/确认/发布。
- 2.3 权限/撤权/离线恢复负向、2.4 真实平台/模型证据、3.1 联合验收 NOT_RUN。

## 回退

- 删除 `crates/asend-desktop/`，从 `Cargo.toml`/`Cargo.lock` 移除成员，删除 `m1-desktop-helper` 归档/证据并还原 `m1-desktop-prototype/tasks.md` 与 `WORK.md`。
