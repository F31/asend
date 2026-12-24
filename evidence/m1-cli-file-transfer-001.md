# CLI 文件业务命令与双进程回环传输

- 时间：2026-12-24
- 环境：WSL2 Linux x64，Rust workspace `--locked`，Node v22.23.1
- 新增：`crates/asend-cli/src/file_cli.rs`、`send-file`/`receive-file` 分发、`crates/asend-cli/tests/file_cli.rs`
- 行为：
  - `receive-file` 绑定 TLS 业务监听与独立 TCP 数据监听，显式信任发送端点，使用核心 `accept_business` + `receive_file_transfer`，接收端使用 `FileManager` 写入 `files/output`，输出 ready 地址与保存摘要字段。
  - `send-file` 从单个普通文件构建 `FileManifest`，显式信任接收端点，使用核心 `connect_business` + `send_file_transfer`，输出 transfer_id/manifest_id/final_digest/route_epoch。
  - 能力声明包含 `durable_receipt/envelope/file_v1/route_epoch` 且 required `file_v1`；不新增依赖/协议字段。
- 验证命令：`cargo test -p asend-cli --test file_cli --locked`
- 结果：双进程回环真实 TLS 控制连接 + 数据通道传输通过；接收文件内容逐字节一致（20,000 字节），`sanitized_transfers` 状态 `SAVED`、`saved_evidence=true`、`final_digest_present=true`。
- 全量门禁：`cargo test --workspace --locked` **189 passed**；fmt/check/clippy；OpenSpec strict 126/126。
- 未测/限制：真实双机、Windows 实机、断点续传、拒绝/取消/伪装端点负向 CLI 场景、桌面运行时文件能力与资源引用端到端 NOT_RUN；接收端为一次性连接后退出，不持久化 CLI 信任绑定（使用命令行显式 --trust）。


## Windows 实机追加验证（2026-12-24）

- 构建：`cargo build --release -p asend-cli -p asend-desktop --target x86_64-pc-windows-gnu --locked` 退出 0（Windows 目标出现既有 `signals.rs unused_mut` 警告，非本轮引入）。
- 真实 Windows/WSL 跨 OS 文件传输：
  - Windows 实机运行重打包后的 `asend-cli.exe send-file`，WSL 运行 `receive-file`；
  - 连接路径：Windows `127.0.0.1:<WSL forwarding port>`（WSL2 localhost forwarding）；尝试 WSL NAT IP 入站失败，未记为产品失败；
  - 发送端输出 `saved`、接收端输出 `saved`，`transfer_id/manifest_id/final_digest` 一致；
  - 20,000 字节样本接收后 `cmp` 完全一致；状态 SAVED 与保存证据由核心测试覆盖。
- Windows 实机桌面壳：将新 `asend-desktop.exe` 在 Windows 运行 `serve --bind 127.0.0.1:49340`，HTTP 获取 `/` 与 `/app.js`，HTML 含 `load-older`，JS 含 `rememberDraft`、`/api/v1/contacts/`、`/api/v1/files/conversation`；确认停止后无遗留进程。
- 未执行：第二台物理机、Windows 作为文件接收端（需要额外入站防火墙端口）、Windows 实机历史/草稿/联系人 API 完整种子数据测试、桌面运行时 `file_v1` 接收。
- 清理：Windows/WSL 临时身份与样本已删除，未保留私钥。
