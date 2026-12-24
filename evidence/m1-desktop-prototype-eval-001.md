# M0.4db m1-desktop-prototype 平台/框架/隐私/依赖评估

- 日期：2026-12-22
- 范围：`m1-desktop-prototype` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**评估文档，非实现/非真机验收；任务 2.2/2.3/2.4/3.1 仍 NOT_RUN。**

## 产出

- `openspec/changes/m1-desktop-prototype/platform-review.md`：
  - 候选框架对比：Tauri 2 + 原生前端（首选）、egui（备选）、Electron（不选）；前端不进入核心默认依赖，独立桌面 crate。
  - 许可证/依赖：不新增核心依赖；Tauri/系统 WebView 许可与平台运行库前提；未安装依赖、未测体积。
  - 平台/隐私：默认局域网、不自动公网/上传、只读快照与动作接口、CSP/IPC allowlist、账号切换清理、日志脱敏、危险操作显式目标、真机/无障碍 NOT_RUN。
  - 核心接口缺口：需要面向 UI 的稳定只读快照/分页/动作查询，不让 WebView 直接访问数据库。
- 任务勾选：`m1-desktop-prototype` 2.1；任务进度 3/7。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 119 passed, 0 failed |

## 未测项/限制

- 未执行 Tauri 构建、各平台打包、系统 WebView/权限/无障碍/高 DPI/文件选择器实测；未收集真实平台/模型证据。
- 未实现 2.2 界面/动作接口原型与 2.3 权限/撤权/离线恢复负向测试；未进行 3.1 联合验收。
- 评估中框架/版本选择在 2.2 实施前仍需复核许可证与体积；不得将本评估视为阶段通过。

## 回退

- 删除 `openspec/changes/m1-desktop-prototype/platform-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
