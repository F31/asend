# 桌面运行时 UDP 发现响应器

- 时间：2026-12-24
- 目标：桌面运行时可直接被附近设备扫描到，不再需要额外启动 CLI `receive-file --discover` 作为响应端。
- 实现：
  - `POST /api/v1/runtime/start` 新增可选 `discover_listen`（UDP 绑定地址），与控制/数据监听同时原子启动；绑定失败返回 400 并关闭已启动运行时；未知字段/非法地址仍拒绝。
  - 运行时启动后以 `DiscoveryResponder` 响应 Probe：实例 ID 取自端点身份前 16 字节，控制端口取自实际 runtime 控制监听端口，别名 `asend-desktop`；不包含正文、密钥或信任信息；不修改发现线协议。
  - 运行时界面新增“发现监听（可选，如 0.0.0.0:49214）”输入，非空时随启动请求提交 `discover_listen`。
- 测试：
  - 桌面 runtime 快照测试启动时传 `discover_listen=127.0.0.1:<udp>`，从本地 UDP Probe 验证 Response 为 `PacketKind::Response`、控制端口一致、别名 `asend-desktop`；
  - 未知启动字段/非法 `data_listen` 负向断言继续通过；
  - 全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI/Desktop release 重建。
- 限制：发现只公布控制端口；文件发送仍需显式/记忆信任，桌面发现端未自动选择发送目标；真实跨机 UDP 广播/防火墙验证仍 NOT_RUN；控制监听为 loopback 时广播控制端口对远端不可达，应配置 LAN/0.0.0.0 监听。

## 发现模式数据端口约定

- 当 runtime 启用 `discover_listen` 且未指定 `data_listen` 时，自动绑定 `控制监听 IP:控制端口+1` 作为数据端口；如果数据端口被占用，启动失败并关闭运行时。
- 当显式指定 `data_listen` 但端口不等于控制端口+1 时，返回 `400 RUNTIME_LISTEN` 并回滚，与 CLI `discover` 推导数据端口的方式一致。
- 快照测试验证显式不匹配端口被拒绝、缺省数据端口等于控制端口+1、UDP 发现响应控制端口正确。
- 限制：控制端口必须可加 1 且不冲突；真实跨机 UDP/TCP 防火墙验证仍 NOT_RUN。
