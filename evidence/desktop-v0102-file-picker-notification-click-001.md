# M0.4ev 浏览器文件选择器本地预览与通知点击回调（D4.4b2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4b2b1（D4.4b2b2 任务栏/真实文件发送/通知会话路由/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**文件选择器仅本地展示名称/大小/类型，不上传、不读取内容；通知点击仅聚焦窗口，不做会话路由。**

## 变更

- `assets/index.html` / `assets/style.css`：偏好区新增本地文件选择控件与状态；补充文件选择样式与操作区换行。
- `assets/app.js`：
  - `#platform-file` change：仅显示 `file.name`、`file.size`、`file.type`（未知显示“未知类型”），提示“不上传、不读取内容”；不调用 FileReader/网络。
  - 测试通知设置 `notice.onclick`：调用 `window.focus()` 并提示“仅聚焦窗口，无会话路由”；不打开链接/不执行命令。
- `tests/frontend_contract.mjs`：模拟文件选择 change 断言名称与“不上传”提示；调用 `Notification.onclick` 断言 `window.focus` 与状态提示。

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

- 未在真实浏览器/平台验证文件选择器外观/拖拽/大文件/取消选择/权限；未实现文件内容读取、上传、发送或文件任务创建；仅展示元数据。
- 通知点击仅 `window.focus()`，无会话/接力详情跳转路由；真实通知中心/静默播放/权限弹窗/多通知去重未验收。
- D4.4b2b2 未实现：任务栏闪烁、真实文件发送与选择器、通知会话路由、真实平台剪贴板差异；真实屏幕阅读器/高 DPI/浏览器验收仍 NOT_RUN。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3 真实跨端流程、D5.4 平台/双机/断电验收未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/style.css,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4b2b1/b2 与 `WORK.md`；删除本证据。
