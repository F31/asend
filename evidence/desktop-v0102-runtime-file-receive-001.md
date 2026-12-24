# 桌面运行时文件接收与资源引用端到端

- 时间：2026-12-24
- 变更：
  - `asend-core::transfer` 新增 `receive_file_transfer_from_offer`，复用现有 `receive_file_transfer_from_offer_io`；原有接收入口保持读取 Offer 后转调，协议/传输逻辑不复制。
  - `asend-desktop` 运行时：
    - 能力声明扩展为 `durable_receipt/envelope/file_v1/group_v1/resource_ref_v1/route_epoch`。
    - 启动时绑定独立数据监听（同控制监听 IP，端口 0），`/api/v1/runtime` 返回 `data_listen_addr`，能力增加 `file_receive=true`、`resource_references=true`。
    - 运行时连接首帧为 `Message::Offer` 时，使用当前运行时身份、绑定端点指纹、共享 `FileManager` 和 `LoadControl(8)` 调用核心文件接收，经 D 数据通道落盘 `files/output` 并记录 `SAVED`/摘要证据。
    - 既有 Envelope 资源引用处理继续通过 `associate_conversation` 写入预绑定；文件 Offer 创建时自动带入 `conversation_id`。
- 测试：
  - 桌面双运行时回环测试新增：核心发送端通过运行时业务/数据监听发送真实文件，接收端输出逐字节一致，`GET /api/v1/files` 出现 `SAVED` 任务；
  - 新增资源引用 Envelope + 文件传输链路：资源引用先到，文件 Offer 后到，接收端会话详情文件列表出现同一 `transfer_id`；
  - 修复测试中既有接力重试读取竞态（重试后等待 150ms，与其它断言一致），并移除重复 clippy allow 属性。
- 验证：
  - `cargo test --workspace --locked` **189 passed**；
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、OpenSpec strict 126/126 通过；
  - Windows 目标 release 重新构建通过（CLI/Desktop）。
- 未完成/限制：
  - 桌面端尚无发送文件任务的 HTTP/UI 入口（当前仅接收；发送端可由核心/CLI 发起）；
  - 无专门文件事件日志流，文件状态通过 `files.sqlite` 投影；
  - 本次改动尚未在 Windows 实机做桌面文件接收端到端验证（需入站端口/转发）；真实双机文件运行时与平台验收仍 NOT_RUN。


## 真实 Windows CLI → WSL 桌面运行时复验（2026-12-24）

- 环境：Windows 11 实机运行交叉构建的 `asend-cli.exe`，WSL2 运行 `asend-desktop serve --bind 127.0.0.1:49360`；Windows→WSL 通过 WSL2 localhost forwarding 访问桌面运行时的控制/数据监听。
- 步骤：桌面创建邀请身份与信任 Windows 发送端点，启动运行时（`/api/v1/runtime` 返回 `listen_addr=127.0.0.1:45503`、`data_listen_addr=127.0.0.1:45357`、`file_receive=true`）；Windows `send-file` 发送 15,000 字节样本。
- 结果：
  - Windows 发送端输出 `saved`，退出码 0；
  - 桌面运行时接收并写入 `files/output/sample.bin`，与源文件逐字节一致；
  - `GET /api/v1/files` 返回 `state=SAVED`、`saved_evidence=true`、`final_digest_present=true`、`file_count=1`、`total_bytes=15000`；
  - 通过桌面 HTTP API `POST /api/v1/runtime/stop` 停止运行时，随后 Ctrl+C 输出 `asend-desktop shutting down`。
- 范围限制：这是 Windows 发送端到 WSL 桌面运行时的真实跨 OS 验证；Windows 作为桌面运行时接收端、真实双机（第二台物理设备）、桌面 UI 文件发送入口仍 NOT_RUN。测试临时身份、样本和进程已清理。
