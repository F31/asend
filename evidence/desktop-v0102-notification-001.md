# M0.4eu 浏览器系统通知与标签页待办提示（D4.4b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4b2a（D4.4b2b 任务栏闪烁/文件选择器/通知点击路由/真实平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅浏览器系统通知的用户显式测试触发与标签页标题待办提示；不后台自动通知、不含消息正文。**

## 变更

- `assets/index.html`：偏好区新增“发送测试通知”按钮。
- `assets/app.js`：
  - `testNotification`：仅点击触发；偏好未载入提示；`do_not_disturb` 开启则不发送；`Notification` 不可用提示；`Notification.permission === "default"` 时请求权限；非 granted 提示未授予；发送标题 `asend`、正文 `测试通知（用户触发，不含消息正文）`、`silent = !sound_enabled`；异常提示发送失败。
  - `syncBadge` 同步角标同时更新 `document.title` 为 `(N) asend 桌面端`（N>0）或恢复标题；不自动后台更新。
- `tests/frontend_contract.mjs`：新增 `Notification` 桩记录标题/选项；断言角标同步后标题含 `(1)`；点击测试通知后标题为 `asend`、正文不含消息正文提示、状态提示成功。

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

- 未在真实浏览器/OS 验证通知权限弹窗/拒绝/静默播放/点击回调/系统通知中心行为；Node 桩仅验证调用参数；未实现通知点击路由/打开会话/权限被拒引导。
- 标题仅更新待办计数，不等同任务栏闪烁/角标；不每轮自动刷新标题；不覆盖未读变化自动同步。
- 通知正文固定测试文案，未接入真实事件通知模板/预览策略/锁屏隐藏正文；不自动发送任何实际消息通知。
- D4.4b2b 未实现：任务栏闪烁、文件选择器、真实平台剪贴板/通知中心差异；真实屏幕阅读器/高 DPI/浏览器验收仍 NOT_RUN。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3 真实跨端流程、D5.4 平台/双机/断电验收未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4b2a/b 与 `WORK.md`；删除本证据。
