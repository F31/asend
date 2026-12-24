# 桌面 UI 真实 Chrome 无头布局回归

- 时间：2026-12-24
- 环境：WSL2 Linux x64 调用 Windows Chrome（`CHROME_PATH=/mnt/c/Program Files/Google/Chrome/Application/chrome.exe`），Node v22.23.1
- 输入：最新 `assets/index.html`、`app.js`、`style.css`（含会话历史、分页、联系人备注、公告会话选择器）
- 脚本：`crates/asend-desktop/tests/layout.mjs`（新增 WSL→Windows 文件 URL/输出路径转换；不改变产品代码）
- 命令：`CHROME_PATH="/mnt/c/Program Files/Google/Chrome/Application/chrome.exe" node crates/asend-desktop/tests/layout.mjs`
- 结果（退出 0）：
  - `1440×900` 栏宽 `78/320/278`，历史 32 条，发送区可见，无横向溢出：通过
  - `1180×800` 栏宽 `68/283/248`：通过
  - `1024×768` 栏宽 `68/283/248`：通过
  - `760×700` 从列表进入会话，底部导航布局，无横向溢出：通过
- 产物：`evidence/UI-01/{1440,1180,1024,760,reference,difference}.png` 已刷新
- 范围限制：合成数据布局回归；真实桌面后端端到端、手动键盘/鼠标、真实屏幕阅读器、高 DPI、多平台 NOT_RUN。布局测试用 mock fetch，不代表真实消息/联系人/文件数据已端到端验证。
