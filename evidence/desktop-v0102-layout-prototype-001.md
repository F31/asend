# 桌面工作台布局与样式重构（D5.2ab）

- 日期：2026-12-24
- 范围：`m1-desktop-v0102-loop` D5.2ab；不改变任何 API/数据/操作语义
- 触发：用户真实 Windows 浏览器验收反馈“整个界面布局比较混乱，没有按照桌面端原型设计的布局和样式进行显示”。

## 变更

- `assets/index.html`：
  - 左侧 `.rail` 从占位禁用按钮改为可用锚点导航：工作台、发送、通知、公告、配对、设备、通讯录、文件，指向对应标题/主区；保留品牌、提示。
  - 主区增加吸顶 `.topbar`（标题“桌面工作台”+ 更新时间），内容包入 `.content-grid` 卡片网格；`deliveries/prefs/send/connect/runtime/inbox` 标记 `.wide` 跨两列；保留所有既有元素 ID（`main`、`quick-filter`、`refresh`、各面板/表单/状态 ID）。
- `assets/style.css`：
  - 参照 `docs/asend_V0.10.2_桌面端_交互原型.html` 的视觉方向：浅灰蓝背景 `#eef1fa`、白色左导航/列表栏、紫蓝主色 `#5b5ce2`、16px 卡片圆角、浅边框与轻阴影、状态 chip、吸顶标题。
  - 主区改为双列卡片网格（≤1280px 单列）；表单 `.notice-form` 两列、textarea 跨列、状态文本跨列；偏好 3 列；按钮/输入统一圆角与焦点环。
  - 保留响应式（≤1100/≤760）、`prefers-reduced-motion`、`prefers-contrast`、`forced-colors`、skip-link。
- 未改 `app.js` 逻辑；前端契约脚本和静态 UI 测试均通过。

## 验证

| 命令 | 结果 |
|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 通过 |
| `cargo test -p asend-desktop --test snapshot --locked desktop_serve_exposes_loopback_snapshot_api_and_static_ui` | 通过 |
| `cargo test --workspace --locked` | **185 passed** |
| fmt / check / clippy -D warnings | 通过 |
| `openspec validate --all --strict --no-interactive` | 126 passed, 0 failed |
| 重新交叉编译 Windows `asend-desktop.exe` | 成功（需用户覆盖后在真实浏览器查看） |

## 第二轮细化（D5.2ac）

- 对齐原型 CSS 变量与视觉：左栏 78px、背景 `#f4f5fc`、56×62 圆角导航项 + 内联线性 SVG 图标；列表栏 320px + chip 快捷定位；主区白底、吸顶标题、无重阴影浅边框卡片；顶部渐变 hero 概览；输入底色/焦点环/紫蓝 `#5858df` 主色；保留响应式与无障碍媒体查询。
- 验证：前端契约、desktop 静态 UI 测试、全量 185 测试通过；重新构建 Windows exe。真实浏览器视觉复验待用户覆盖刷新确认。

## P0/P1 导航与分页重构（D5.2ad）

- 左栏改为原型结构：5 个主导航按钮（消息、通讯录、我的设备、文件、通知）+ 底部设置齿轮图标 + 我的头像按钮；使用内联 SVG 与选中态/aria-current。
- 新增页面容器：`page-messages/directory/devices/files/notifications/settings/profile`；全局标题/副标题随页面切换；消息页采用 320px 收件箱列表 + 主操作区 + 278px 会话信息侧栏；其他页面点击导航后隐藏消息列表并显示对应内容。
- 现有面板全部保留唯一 ID 迁移至对应页面：消息=投递+发送/群发/接力，通讯录=通讯录，我的设备=配对+运行时+设备+流程，文件=文件任务，通知=群公告，设置=通知与声音，我的=助手+成员+托管/恢复；143 个 ID 无重复。
- `app.js` 新增受保护的 `showPage`/导航绑定：缺失元素时安全跳过；前端契约测试新增默认消息页、切换设备/我的/通知/设置/消息及隐藏列表断言。
- 验证：前端契约、全量 **185 测试**、fmt/check/clippy、OpenSpec strict **126/126** 通过；重建 Windows `asend-desktop.exe`。

## P2/P3 页面细化（D5.2ae）

- 通讯录页：渐变 hero + 分区 chips（我的设备/联系人/群组/智能助手/应用与服务/附近设备，当前只做展示提示）。
- 我的设备页：hero + 「快速投送」「连接与配对」按钮 + 页内页签（最近接力/运行时/连接与配对/流程缺条件）；快速投送会切回消息页并滚动到发送区。
- 文件页：文件中心 hero（接收资料/中断恢复/保存证据说明）；通知页：通知中心 hero；设置页：设置 hero；我的页：带头像的个人空间 hero。
- 前端契约新增设备页快捷投送返回消息页断言；全量 **185 测试**、静态测试通过，重新构建 Windows 桌面 exe。未实现原型中完整弹窗/成员逐层详情/移动端底部导航。

## P4 渐进披露（D5.2af）

- 消息页保留接力类型与“发送设备接力”主操作；群发参数与成员、接力同步设置分别收进 `<details class="sub-panel">` 折叠分组，内部两列布局；减少一屏铺满表单的混乱。
- 全部字段 ID、事件绑定与请求逻辑保持不变；前端契约、静态 UI 测试、全量 185 测试通过，重新构建 Windows exe。

## P5 响应式与视觉收口（D5.2ag）

- `≤760px`：左侧 rail 转为底部固定导航（5 主导航 + 设置/我的，毛玻璃白底），隐藏品牌/提示，消息列表隐藏，主区底部留出导航高度，hero/卡片减小圆角与内边距。
- 锚点滚动增加吸顶偏移；细滚动条；按钮按压与颜色过渡遵循减少动态规则；保留高对比/forced-colors。
- 前端契约、静态 UI 测试、全量 **185 测试**通过；重建 Windows exe；真实浏览器窄窗口视觉复验待用户完成。

## 未测项/限制

- 未在真实 Windows 浏览器中截图/目视验收新布局，仅静态测试与契约测试通过；用户需更新 exe 后刷新确认视觉/响应式/高对比细节。
- 本次是布局/样式重构，不是 `docs/asend_V0.10.2_桌面端_交互原型.html` 的完整像素级复刻；原型中的聊天会话三栏、移动端底部导航、弹窗/壁纸/头像等演示内容未全部实现；当前仍是功能控制台 + 桌面壳层。
- 未测真实浏览器键盘导航全部路径、屏幕阅读器语义、高 DPI/缩放、打印/窄窗口细节。

## 回退

还原 `crates/asend-desktop/assets/{index.html,style.css}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.2ab 与 `WORK.md`；删除本证据。
