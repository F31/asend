# WSL→Windows 桌面运行时文件数据通道复验与独立 data_listen 配置

- 时间：2026-12-24
- 环境：WSL2 Linux x64 桌面发送 API → Windows 11 x64 桌面运行时接收端；两端通过 WSL2 mirrored localhost（127.0.0.1）控制连接，Windows 运行时默认数据地址 `127.0.0.1:<ephemeral>`。
- 前置修正：之前失败路径中包含向数据监听端口发起的原始 TCP 探测连接；该探测连接停留在 listener backlog，随后真实传输 accept 到探测连接并导致 TLS 握手 EOF。本轮不进行裸 TCP 探测，直接发起正式 TLS 数据通道传输。
- 结果：
  - 默认 `runtime/start`（不传 data_listen）成功，Windows 返回 `listen_addr=127.0.0.1:52756`、`data_listen_addr=127.0.0.1:52757`；
  - WSL `/api/v1/files/send` 返回 200 `SAVED`，transfer_id `595057787ce2cf3929819ae67deab1ea`；
  - Windows `/api/v1/files` 显示 incoming `SAVED`、`saved_evidence=true`、`final_digest_present=true`、`total_bytes=34`；
  - Windows `/api/v1/files/events` 顺序 `LIST→ARMED→SAVED`，方向 incoming；
  - Windows 输出文件逐字节一致（`cross-os-default-bind-content-2026`）。
- 新增可选配置：`POST /api/v1/runtime/start` 支持显式 `data_listen`（默认仍为控制监听 IP 的端口 0；HTTP API 仍仅允许回环 `listen`），用于需要固定/局域网数据监听的显式配置。
- 验证：桌面 snapshot 测试覆盖默认数据地址、显式 `data_listen`、非法地址 400、未知字段 400；全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows release 桌面 exe 重建。
- 限制：仍是同一宿主 WSL↔Windows，不替代第二台物理设备；真实 Tauri/系统 WebView、屏幕阅读器、OS 高 DPI 与物理双机/断电/弱网仍 NOT_RUN。测试临时防火墙规则与临时目录已清理。
