# M0.4ey 通知点击聚焦路由切片（D4.4b2b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4b2b2a（D4.4b2b2b 任务栏/真实文件发送/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅浏览器测试通知点击后的本地聚焦路由；不自动复制、不执行命令、不打开链接。**

## 变更

- `assets/app.js`：
  - 抽出 `focusLatestRelay()`：重新加载接力列表并聚焦最新待确认接力的复制按钮；无待确认返回 false 并提示。
  - Ctrl/⌘+Alt+V 与测试通知 `onclick` 复用该逻辑。
  - `notice.onclick`：先 `window.focus()`，再 `focusLatestRelay()`；无待确认时聚焦 `#inbox` 并提示“仅聚焦窗口”；不自动复制/执行/打开。
- `assets/index.html`：收件箱容器增加 `tabindex="-1"` 以支持程序聚焦。
- `tests/frontend_contract.mjs`：通知点击后等待异步加载并断言 `window.focus`、状态提示“定位到最新待确认接力”、存在活动焦点元素。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 未在真实浏览器/通知中心验证点击回调、窗口聚焦权限、后台标签页行为；Node 桩仅验证异步调用与焦点元素。
- 无真实事件通知链路/消息→通知模板/点击跳转到具体会话或接力详情；仅定位接力复制按钮或收件箱区域。
- 未实现任务栏闪烁、真实文件发送/选择器联动、平台剪贴板差异、真实屏幕阅读器/高 DPI/浏览器验收；D4.4b2b2b/D5.4 仍 NOT_RUN。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3b2 文件/托管/治理真实双机未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4b2b2a/b 与 `WORK.md`；删除本证据。
