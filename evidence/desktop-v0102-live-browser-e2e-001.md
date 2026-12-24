# 真实浏览器连接真实桌面后端端到端冒烟（含真实历史/文件种子）

- 时间：2026-12-24
- 脚本：`crates/asend-desktop/tests/live_browser.mjs`
- 环境：WSL2 启动两个真实 `asend-desktop serve`（独立临时数据目录，127.0.0.1 random port，A 发送/B 接收）；Windows Chrome headless 通过 WSL2 localhost forwarding 访问 B 的真实页面。
- 真实数据准备（全部经真实桌面 API/运行时，非 mock）：
  - A/B 各自 invite 生成身份，互相 runtime/trust；
  - B 启动真实 Node 运行时；
  - A 创建 direct 会话，并通过 `/api/v1/messages/send` 向 B 发送 101 条真实消息（history-message-001…101），B 运行时接收并入库；
  - A 通过 `/api/v1/files/send` 向 B 发送真实文件，B 接收落盘；B `/api/v1/files/conversation` 绑定到该会话；
  - B 保存联系人备注“真实浏览器联系人”和草稿“真实浏览器草稿”。
- 浏览器：Chrome headless 新实例（独立 profile、1280×800、virtual-time-budget 10000）加载 B `/`，执行 `--dump-dom` 与截图。
- 断言全部通过：
  - 会话标题显示联系人备注；
  - 收件箱显示“会话 1 · 未读消息 101”；
  - 消息时间线显示第 101 条，第 1 条未在首屏（触发分页边界）；
  - `load-older` 按钮可见（真实 `has_more`）；
  - 草稿可见；
  - 会话详情显示成员备注；
  - 会话详情显示“共享文件 1”；
  - 文件任务显示“接收 · 文件 1 个”、`SAVED`、保存证据；
  - 文件事件列表显示“· 接收 · SAVED ·”；
  - 页面无“读取失败”。
- 截图：`evidence/UI-01/live-browser.png`
- 未覆盖/限制：
  - 未在真实浏览器中点击“加载更早消息”/切换导航/发消息/复制接力等手动交互（仅真实后端首屏 DOM 断言）；
  - 真实屏幕阅读器、高 DPI、多平台浏览器仍 NOT_RUN；
  - 真实 Windows 桌面后端 + 真实浏览器可后续复用脚本。


## 真实浏览器交互、高 DPI 与可访问性树追加（2026-12-24）

- 同一真实种子场景追加 Chrome CDP 自动化：
  - `Accessibility.getFullAXTree` 存在“加载更早消息”“文件”“设置”可访问名称；
  - `Emulation.setDeviceMetricsOverride(1280×800, deviceScaleFactor=2)` 后 `window.devicePixelRatio=2` 且 `scrollWidth <= innerWidth`，截图 `evidence/UI-01/live-browser-highdpi.png`；
  - 真实点击 `#load-older` 后时间线出现 `history-message-001`、消息事件节点数 101、最新 `history-message-101` 仍在且按钮隐藏；
  - 真实点击“文件”导航显示文件页且文件事件 `SAVED` 可见；
  - 真实点击“消息”导航返回消息页可见。
- 断言全部通过。
- 限制：高 DPI 为 Chrome 模拟而非操作系统真实缩放；可访问性树检查不等于真实屏幕阅读器（NVDA/JAWS/Orca）人工验收；点击由 CDP 触发，不替代人工手动交互；真实 Windows 浏览器/多平台仍 NOT_RUN。
