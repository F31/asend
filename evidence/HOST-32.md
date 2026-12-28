# HOST-32 CLI 中断续传入口、接收端自动 Resume 分派与真实双机断点续传

2026-12-27，任务 **HOST-32**（按建议优先级推进真实双机中断续传/恢复：补齐 CLI 续传入口与接收端自动处理 Status/Resume 首帧，并完成真实双机 512 MiB 断点续传验证）。基线 `3140687`（工作区含 HOST-19～HOST-31 未提交改动）；未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 问题与目标

- 现有 `send-file`/`receive-file` CLI 只有一次性传输，没有续传发送入口；`receive-file` 首次控制帧只接受 `Offer`，无法处理发送端先发 `Status` 再发 `Resume` 的续传流程。
- `receive-file` 单次等待握手仅 10 秒，真实双机人工协调时容易在发送端启动前超时退出。
- 目标：CLI 支持 `resume-file-send`；接收端同一 `receive-file` 入口自动处理 `Status`/`Resume`；等待窗口延长为 120 秒；保持 HOST/协议/schema 不变；完成真实双机中断续传。

## 2. 红灯与实现

### 红灯

在 `crates/asend-cli/tests/file_cli.rs` 新增 `resume_file_send_cli_resumes_seeded_paused_transfer_over_new_connection`：

- 预置接收端 `files.sqlite` 中固定 transfer_id 的 PAUSED 部分传输（已写第一块 64KiB）；
- 启动 `receive-file`，再由发送端执行 `resume-file-send --transfer-id ... --last-epoch 1`；
- 期望接收端经 `Status → Resume` 续传剩余块并 `SAVED`、epoch=2、输出文件字节与源一致。
- 修复前退出 **101**：`resume-file-send` 未识别（stderr `usage: asend-cli node`，`evidence/HOST-32/red-resume-cli.log`）。

### 实现

- `crates/asend-core/src/transfer/receive.rs` `receive_file_transfer_io`：
  - 首次控制帧循环自动分派：`Offer` → 既有新建接收；`Resume` → `resume_file_transfer_from_io`；`Status` → 按当前连接 peer 主体与 transfer_id 查 manifest 并 `reply_status`，继续等待 Offer/Resume；其他帧拒绝。
- `crates/asend-cli/src/file_cli.rs` 与 `crates/asend-cli/src/main.rs`：
  - 新增 `resume-file-send` 子命令与严格参数解析（`--data-dir`/`--addr`/`--data-addr` 或 `--discover`、`--domain`/`--peer`、可选 `--trust`、必填 `--transfer-id`/`--last-epoch >=1`/`--file`）；
  - 调用 `AppService::resume_file_send`，输出 `asend-resume-file-send saved transfer_id=... manifest_id=... final_digest=... route_epoch=...`；
  - `receive-file` 接收等待由单次 10s 改为在 `DEFAULT_FILE_RECEIVE_WAIT`（kernel config 120s）窗口内循环 `accept_one`，容忍握手超时/异常探测，找到有效发送端后正常进入 Offer/Resume 分派；
  - 不改协议、schema、hosting 逻辑或外部依赖。
- `crates/asend-kernel/src/config.rs` 新增 `DEFAULT_FILE_RECEIVE_WAIT = 120s`。
- `crates/asend-core/tests/architecture.rs` 守卫补充 `resume_file_send` app 调用（保持 29 项）。

## 3. Windows 二进制更新

- 原生 MSVC release 重建退出 0（`evidence/HOST-32/build-msvc-release-wait.log`，6m10s）；包更新至 `target/hosting-plan-b-windows-x64.zip`。
- 新 `asend-cli.exe` SHA-256 `e649bf39341fea5207895e4265749c481756853252b117a1afa49acc319dee53`；`asend-desktop.exe` `a4e48a7ba8cc751e7bb90e405a912fb2ea098816ffbe6b0767dc75d2df506e2b`。
- 目标笔记本已更新并按哈希/用法验证。

## 4. 真实双机断点续传验收（2026-12-27）

- 环境：当前主机 WSL/Linux `192.168.124.5` ↔ Windows 笔记本 `192.168.124.18`，端口 `40410/40411`。
- 测试文件：`target/accept-31/resume-large.bin`，512 MiB，原始 SHA-256 `9acca8e8c22201155389f65abbf6bc9723edc7384ead80503839f49dcc56d767`；固定 `transfer_id=51515151515151515151515151515151`。
- 首次中断：笔记本启动新 `receive-file` 并在 120s 窗口接收；当前主机 `timeout -s KILL 2s asend-cli send-file ... --transfer-id 5151...` 强制中断，退出码 137（`evidence/HOST-32/first-interrupted-send-2.log`）。
- 接收端如预期输出 `peer closed connection ... TLS close_notify` 错误并保留部分传输（`evidence/HOST-32/dual-machine-resume-b.log`）。
- 重启 `receive-file` 后，当前主机执行：
  `asend-cli resume-file-send --data-dir target/accept-31/peer-a --addr 192.168.124.18:40410 --data-addr 192.168.124.18:40411 ... --transfer-id 51515151515151515151515151515151 --last-epoch 1 --file target/accept-31/resume-large.bin`
  退出 **0**：`asend-resume-file-send saved transfer_id=51515151515151515151515151515151 manifest_id=82a982f54fdeeb582178c13f7bddfd9532c9dbee108a145ca5e636d757c55398 final_digest=6275f1772b826afcdd19720cfaf08356ca50b7d1624ef79d4557533c9496ebbf route_epoch=2`（`evidence/HOST-32/resume-send-a.log`）。
- 笔记本接收端正常显示 `asend-receive-file saved ... route_epoch=2 output_dir=C:\asend-acceptance\node-b\files\output`，且用户确认 `certutil -hashfile ...\resume-large.bin SHA256` 与发送端原始哈希 `9acca8e8...56d767` 一致（`evidence/HOST-32/dual-machine-resume-b.log`）。
- 结论：真实双机中断 → PAUSED 部分状态 → 新连接 `Status`/`Resume` 自动分派 → epoch 1→2 续传剩余块 → SAVED 落盘 → 512 MiB 哈希一致，验证通过。仍非 HOSTING ND06～47 全量/断电/容量/跨实现验收。

## 5. 本地验证

- `cargo test -p asend-cli --test file_cli --locked --offline`：退出 0，**6 passed**（`evidence/HOST-32/file-cli.log`、`file-cli-after-wait.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 0，**29 passed**（`evidence/HOST-32/architecture-after-wait.log`）。
- `cargo fmt --all -- --check`：退出 0（`evidence/HOST-32/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 0（`evidence/HOST-32/clippy.log`）。
- `./scripts/ci-check.sh`：改为 120s 等待后的那次后台全量运行被工具 10 分钟超时终止（`evidence/HOST-32/ci-check-after-wait.log` 未完成，不作为通过证据）；包含该改动的最终全量运行在 HOST-33 修复后完成并通过：退出 0、112 个 test result、394 passed / 0 failed、openspec 127 passed（`evidence/HOST-33/ci-check-after-fix.log`）。

## 6. 边界与 NOT_RUN

- 真实双机验证覆盖 Linux/WSL 当前主机 ↔ Windows 笔记本的 LAN 传输中断续传；非 HOSTING ND06～47 全量验收。
- 真实双机断电/介质损坏、弱网丢包/高延迟、跨实现互通、外部存储/CDN、附件25容量演练、平台远程控制面仍 `NOT_RUN`。
- 观察项：配对 Pending 绑定过期后节点 `trusted` 统计仍计数（留待后续诚实显示修复）。

## 7. 回退方式

- 还原 `receive.rs` 首次控制帧分派为仅 Offer；移除 `file_cli.rs` `resume-file-send` 解析/执行与等待循环，还原 `main.rs` 子命令分发、kernel `DEFAULT_FILE_RECEIVE_WAIT`、architecture 守卫、`file_cli` 新测试；删除 `evidence/HOST-32*`、`target/accept-31/resume-large.bin` 等测试产物与 `WORK.md` 行；不改 schema/协议，不删除历史证据/用户文件。
