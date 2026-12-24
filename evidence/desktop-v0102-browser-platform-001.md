# M0.4et 浏览器提示音/待办角标适配（D4.4b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4b1（D4.4b2 系统通知/任务栏/文件选择器/真实平台剪贴板保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅浏览器 Web API 的用户显式触发适配；不后台自动播放/不自动设置角标；不监听剪贴板。**

## 变更

- `assets/index.html`：偏好操作区新增“试听提示音”“同步待办角标”按钮与平台状态区域。
- `assets/app.js`：
  - `playTestTone`：用户点击时才创建 `AudioContext`；依次检查偏好已载入、请勿打扰、声音开关/音量、提示音是否为静音；按个人消息提示音名映射频率（清泉660/轻叩520/双铃880/上扬780/星点990/回声440），增益=volume/100×0.2，0.15s 播放后释放；无 `AudioContext`/异常显示“不可用/播放失败”。
  - `syncBadge`：仅在用户点击时检查 `navigator.setAppBadge`，用当前已加载的 inbox 未读数 + relay 待确认数调用；API 不可用/失败提示；不后台更新。
  - 状态记录：`renderInbox` 保存未读数，`loadRelay` 保存 `incoming_pending`。
- 前端契约脚本：假 `window.AudioContext` 记录创建/启动，假 `navigator.setAppBadge` 记录计数；断言试听创建并启动振荡器、角标同步 count=1、状态提示。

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

- 真实浏览器/平台音频输出、自动播放策略、输出设备/音量、`AudioContext` 实际波形未验证；Node 桩只验证调用；未实现按会话/事件选择提示音试听（当前用个人消息提示音）。
- 角标仅在点击时设置，未实现未读/待办变化自动同步、清零 `clearAppBadge`、权限被拒后的引导；真实 OS 应用角标支持情况未验收。
- D4.4b2 未实现：系统通知权限/点击路由、任务栏闪烁/角标平台差异、文件选择器、真实平台剪贴板；真实屏幕阅读器/高 DPI/浏览器验收仍 NOT_RUN。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3 真实跨端流程、D5.4 平台/双机/断电验收未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4b1/b2 与 `WORK.md`；删除本证据。
