# Windows 桌面运行时文件接收与事件验证

- 时间：2026-12-24
- 环境：Windows 11 实机运行最新交叉构建 `asend-desktop.exe`（serve 127.0.0.1:49374，data dir 临时目录），运行时能力含 file_receive/resource_references；WSL 通过 127.0.0.1 访问 Windows 服务 API。
- Windows 本机 CLI → Windows 桌面运行时（真实 Windows 进程间 TLS 控制 + D 数据通道）：
  - 桌面 API 创建邀请、信任 CLI 发送端点并启动运行时（control 127.0.0.1:49770，data 127.0.0.1:49771）；
  - Windows `asend-cli.exe send-file` 发送 15,000 字节文件，退出 0；
  - 桌面 `files/output/sample.bin` 与源文件逐字节一致；
  - `GET /api/v1/files` 返回 `direction=incoming`、`state=SAVED`、`saved_evidence=true`、`final_digest_present=true`、`file_count=1`、`total_bytes=15000`；
  - `GET /api/v1/files/events` 返回 `LIST → ARMED → SAVED` 事件序列，均含 `direction=incoming` 与 transfer_id。
- WSL CLI → Windows 桌面运行时（跨 OS 尝试）：
  - 修正 CLI 本地域/端参数后，控制 TLS 握手、Offer/Manifest 接收与 `LIST/ARMED` 事件成功（数据已写入 Windows files.sqlite）；
  - D 数据通道从 WSL 经 127.0.0.1 forwarding 到 Windows 时 TLS 握手超时/EOF（Windows 侧记录 tls handshake eof）；相同 Windows 桌面运行时由 Windows 本机发送成功，WSL↔WSL 与 Windows→WSL 均已通过，因此记录为该 WSL→Windows loopback 路径/环境问题，未归因为桌面运行时数据通道缺陷；
  - 该次尝试未得到 SAVED，保留为未决风险，后续可用物理双机或管理员入站端口配置复核。
- 清理：已停止运行时与桌面/CLI 进程，删除临时身份、样本与目录。
- 限制：物理第二台机器、Windows 管理员入站端口/跨 OS WSL→Windows 数据通道复核、Windows 出站桌面 API 发送真实对端仍 NOT_RUN。
