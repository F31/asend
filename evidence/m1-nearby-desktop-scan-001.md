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
