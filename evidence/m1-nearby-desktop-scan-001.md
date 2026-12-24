# 桌面附近设备扫描 API 与 UI 面板

- 时间：2026-12-24
- 目标：把发现能力接入桌面产品入口；扫描结果只展示，不自动信任。
- 实现：
  - 核心 `discovery::browse_once`：复用现有 Probe/Response 线协议收集多个响应、按地址+实例去重、忽略非匹配/无效包；CLI 发现改为复用该函数。
  - 桌面新增 `POST /api/v1/nearby/scan`（要求会话令牌与 Origin）：可选 `target`，默认 `255.255.255.255:49214`；UDP 广播/单播探测 2 秒，返回 `items[{address,alias,instance_id}]`、`auto_trusted=false`、`requires_explicit_trust=true`；非法 target/未知字段 400，令牌/Origin 缺失 401/403，绑定/发送失败 500。
  - 桌面“附近设备”页新增“扫描附近设备”按钮、状态与结果卡片；显示别名、地址、实例 ID，并明确提示发现不自动信任、需配对或显式信任。
- 测试：
  - 桌面快照测试用本地 UDP 响应器验证未授权 401、无 Origin 403、发现结果 address/alias/instance 与不自动信任字段；
  - CLI 发现/自动发送/无接收端负向测试继续通过；
  - 全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI/Desktop release 重建。
- 限制：当前响应器来自 CLI `receive-file --discover`（桌面运行时暂未常驻 UDP 响应器）；真实跨机 UDP 广播/防火墙、多设备桌面交互、二维码与免配对快传仍 NOT_RUN。

## 扫描结果填入文件发送表单

- 附近设备卡片新增“填入文件发送地址”：点击后自动把扫描到的控制地址填入 `file-send-addr`，并把控制端口+1 填入 `file-send-data-addr`；状态提示“仍需选择已信任会话”。
- 不自动信任设备，不自动发送；用户仍需选定有已激活端点绑定的会话与本机文件路径。
- 前端契约测试新增附近页点击、扫描结果渲染、地址/相邻端口填入、返回我的设备隐藏附近列表断言。
- 全量测试、fmt、clippy、OpenSpec strict 126/126 通过；Windows Desktop release 重建。
