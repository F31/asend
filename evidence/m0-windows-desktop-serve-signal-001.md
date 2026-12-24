# Windows 桌面 serve Ctrl+C 优雅停止（1.4b2b2a）

- 日期：2026-12-24
- 范围：`m0-residual-backlog` 1.4b2b2a；1.4b2b2b 真实句柄/强制终止/服务管理器等仍 NOT_RUN
- 环境：Windows 11 x64 笔记本 `10.0.0.142`，交叉编译 `asend-desktop.exe`

## 发现

- 原始 `asend-desktop.exe serve --data-dir C:\asend\desk-b --bind 127.0.0.1:49400` 按 Ctrl+C 后直接退出，`$LASTEXITCODE=-1073741510`（0xC000013A `STATUS_CONTROL_C_EXIT`），没有优雅关闭日志，运行时无法排空。

## 修复

- `crates/asend-desktop/src/main.rs` `serve`：注册 `tokio::signal::ctrl_c()`，在 accept select 中收到 Ctrl+C 后打印 `asend-desktop shutting down`，取出 runtime stop 通知发送 `true`，等待 runtime task 最多 10s（超时 abort），返回退出码 `130`。
- 新增 Unix 回归测试 `desktop_serve_ctrl_c_exits_130`：启动 `serve` 读取 listening 行，发送 SIGINT，断言退出码 130 和 stderr 含 `asend-desktop shutting down`。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo test -p asend-desktop --test snapshot --locked desktop_serve_ctrl_c` | 1 passed |
| `cargo test --workspace --locked` | **185 passed** |
| fmt / check / clippy -D warnings | 通过 |
| 重新交叉编译 Windows `asend-desktop.exe` | 成功 |
| Windows 实机覆盖新 exe 后空闲 Ctrl+C | 输出 `asend-desktop shutting down`，`EXIT=130` |
| Windows 实机 runtime 运行中（`state=running`，监听 0.0.0.0:49311）Ctrl+C | 输出 `asend-desktop shutting down`，`EXIT=130`；随后 `netstat -ano \| findstr 49311` 无输出（端口已释放） |

## 未测项/限制

- 已验证空闲与 runtime 运行中（无活跃连接）的 `serve` Ctrl+C，runtime 端口释放；未验证浏览器/在途连接活跃时 10s 排空超时路径、强制终止、句柄泄漏、服务控制管理器/电源事件。
- Unix 回归测试只验证退出码和日志，未断言 runtime 任务实际停止；Windows 实机未采集 runtime 内部状态。

## 回退

还原 `crates/asend-desktop/src/main.rs` serve 信号处理与 `tests/snapshot.rs` 测试；还原 `m0-residual-backlog/tasks.md` 1.4b2b2a/b 与 `WORK.md`；删除本证据。
