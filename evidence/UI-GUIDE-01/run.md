# UI-GUIDE-01 运行记录

2026-12-25，Windows，E:\projects\asend，git HEAD f98a3c1，初始工作树干净，Node 24.13.0。任务为评审并输出开发建议，未修改产品与原测试。输入为 docs 与 reference/ui 下 V0.10.2 原型，SHA256 均为 15FFC7A7F641DA7238A55D75217639FC48494C114914B859CE8600BCF8FDE950。

- node crates/asend-desktop/tests/frontend_contract.mjs 退出 0。读 assets 三份资源、src/projections.rs、src/assets.rs、layout.mjs、live_browser.mjs 和已存截图。
- node target/ui-guide-review.mjs 退出 0。临时取 layout.mjs 的合成响应和本地前端资源，另用原型本地副本调用 go、create、settings。当前前端分别点击 nav-messages、add-device、nav-directory、nav-devices、nav-files、nav-notifications、nav-settings。隔离无头 Chrome，1440×900、缩放 1，7 组 14 图尺寸检查通过。原型为演示群聊，当前消息为单聊夹具，文件及通知数据量不等。只比较布局与入口，不据此判定真实业务状态或像素通过率。
- Chrome 渲染 index.html#grid 退出 0，人工检查七组顺序与画面。复现例为消息页点＋，目标打开新建与连接浮层，当前跳到设备配对表单。plan.md 列出处置与验收。
- 本轮 NOT_RUN 包括重新构建与真实客户端、Rust 全量、四视口全量、系统剪贴板、系统通知、双机、扫码和屏幕阅读器。以往截图与本轮测试分开。回退仅移除新增 UI-GUIDE-01 目录、WORK.md 对应记录及本次临时生成的 target 评审文件。下一步 V01。
