# 真实 Windows 桌面发送 API → WSL 桌面运行时文件闭环

- 时间：2026-12-24
- 环境：Windows 实机运行最新交叉构建 `asend-desktop.exe serve`（127.0.0.1:49378）；WSL 运行真实 `asend-desktop serve`（127.0.0.1:49377）及 Node 运行时。
- 链路：WSL 侧驱动双方真实桌面 API，Windows 桌面 `/api/v1/files/send` 以 `C:\tmp\asend-win-a2\send.txt` 为源文件，经 Windows→WSL localhost forwarding 连接 WSL 桌面运行时控制/数据监听。
- 结果：
  - Windows 发送 API 返回 `SAVED`、最终摘要、epoch 与 conversation_id；
  - Windows 发送方 `/api/v1/files`：`direction=outgoing`、`state=SAVED`、`saved_evidence=true`、会话绑定正确；
  - Windows 发送方 `/api/v1/files/events`：`LIST → SAVED`，方向均为 `outgoing`；
  - WSL 接收方 `/api/v1/files`：`direction=incoming`、`state=SAVED`、`saved_evidence=true`；
  - WSL 接收方 `/api/v1/files/events`：`LIST → ARMED → SAVED`，方向均为 `incoming`；
  - 接收端 `files/output/send.txt` 与源文件逐字节一致（12,000 字节）。
- 修复：真实测试发现发送方 `LIST` 事件在 `direction` 更新为 outgoing 前记录为 incoming；`record_outgoing_saved` 事务内同步更新该 transfer 的历史事件方向，新增核心断言；复测通过。
- 验证：全量 **190 passed**、fmt/check/clippy、OpenSpec strict 126/126；Windows 交叉构建 exe 更新。
- 已清理临时的 Windows/WSL 进程、身份、样本与目录。
- 限制：WSL→Windows 反向跨 OS 数据通道仍因环境路径/无管理员入站端口未决；第二台物理机未测；B 端文件会话绑定仍通过显式 API（本轮未发送资源引用消息）。
