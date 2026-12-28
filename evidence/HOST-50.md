# HOST-50 SSH 驱动真实双机 HOST-42/43/44 验收（全部 PASS）

2026-12-27，任务 **HOST-50**：使用 HOST-49 的 SSH 驱动脚本，以当前 Linux 主机（WSL）为 provider/platform 服务端，Windows 笔记本 `192.168.124.18`（用户 `lenovo`，OpenSSH Server + 公钥）为真实客户端，执行真实双机 HOST-42/43/44 验收。最终干净运行 **run-11 三项全部 PASS**；工作区含 HOST-19～HOST-49 未提交改动；未提交、未推送。

## 1. 真实联调发现与脚本修正

1. **Windows OpenSSH `AutoRun=chcp 65001` 输出污染 `scp/sftp`**：笔记本 `HKLM\Software\Microsoft\Command Processor\AutoRun` 导致每次 cmd 输出 `Active code page: 65001`，`scp/sftp` 报 `Received message too long`；未修改笔记本注册表/系统设置。
2. **反向网络不可达**：笔记本无法直接访问当前主机 `192.168.124.5`（WSL 镜像网络入站不可达，ping 100% 丢包）；改为 **SSH 反向隧道**：
   - 本机临时 HTTP staging server (`127.0.0.1:<port>`) + `ssh -N -R 127.0.0.1:<port>:127.0.0.1:<port>`，Windows PowerShell WebClient 从本机回环下载包/helper/测试原件，随后 `Get-FileHash` 校验；
   - 每个 Linux 测试服务仅绑定 `127.0.0.1:0`，由 `ssh -N -R 127.0.0.1:<remote_port>:127.0.0.1:<local_port>` 暴露给笔记本本机回环；Windows `asend-cli.exe` 通过 `127.0.0.1:<remote_port>` 与 Linux 服务建立端到端 mTLS（SSH 隧道仅承载 TCP，不终止应用 TLS）。
   - 不修改笔记本入站防火墙、不开放测试端口；网络路径为真实跨机 LAN SSH 隧道承载。
3. **脚本修复**：PowerShell 统一 `-EncodedCommand`/`-OutputFormat Text` + 静默 progress；`remote_file_hash` 从含 cmd 输出的日志提取 64 位 hex；修正 `remote_cli_ok/fail` 调用名与 `CURRENT_CASE`；修复反向隧道/HTTP staging 进程清理（避免遗留 ssh 连接）；对 SSH 连接级错误（exit 255/124）最多 3 次重试并保留尝试日志（业务错误不重试，所有操作按 operation_id 幂等）。
4. 脚本自检 `scripts/tests/dual-machine-acceptance-test.sh` 通过（含 `transport=ssh-reverse-tunnel` 断言）。

## 2. 最终真实双机结果（evidence/HOST-50/run-11）

- SSH：`lenovo@192.168.124.18`（`jiangjinfengpc\lenovo`）公钥登录成功；
- 包准备：SSH 反向 HTTP 隧道上传 `hosting-plan-b-windows-x64.zip`；远端 zip SHA-256 `068842a9...6d7f` 与 CLI `9ee847f7...a9e4` 校验匹配；解压并运行真实 Windows `asend-cli.exe`。
- **HOST-42 PASS**（`evidence/HOST-50/run-11/remote-status42.log` 等）：
  - Windows 客户端 `hosting-platform-remote-status` 返回 `result=success code=HOSTING_REMOTE_OK`，公开 payload 含对象/租户/租约/审计摘要与 `remote_control_enabled=false`/`content_bytes_accessible=false`，无 secret/`storage_ref`/源文件名；
  - 同 operation replay 返回 `payload=-`；`hosting-platform-remote-events` 返回 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ` 无 secret；
  - 错误服务主体返回 `result=rejected code=HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`。
- **HOST-43 PASS**（`remote-retrieve43.log`、`remote-retrieve43-replay.log`、`remote-retrieve43-blocked.log`、`remote-saved-hash43.log`）：
  - Linux provider 删源后 Windows 客户端取件输出 `state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`；
  - Windows 落盘文件 `Get-FileHash` SHA-256 `e6ee3d87a1f74acb38172652b84eadb14efb427d434616bcea74ec5cfdd2f0de` 与 Linux 源一致；
  - 同 operation replay 返回相同 `transfer_id=4e4368e702ef6b0b8e1e2d336755115b` 并保持 SAVED；
  - 目标已存在的新 operation 返回 `HOSTING_LOCAL_SAVE_FAILED` 且无 `member_saved=true`，原落盘哈希不变。
- **HOST-44 PASS**（`remote-contrib44-*.log`、`remote-original-hash44-*.log`）：
  - 未同意 enable 返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`；同意 enable ACTIVE；
  - 上传 600 字节成功；立即 5000 字节返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`；等待 1.2s 后上传 600 字节累计 `uploaded_bytes=1200`、`revision=3`；
  - stop expected-revision 3 后 `state=STOPPED`、revision 4；停后上传返回 `HOSTING_CONTRIBUTION_STOPPED`；
  - Windows 成员个人原件 SHA-256 `dd3cbecfd05fb1abf7c2cc46e8a57e0f2b6320086f2f8d3e982f81a36869f206` 在协传停用后保持不变。
- run-11 结束后无残留 SSH 反向隧道/本地服务进程。

- 最终全量 `./scripts/ci-check.sh`：退出 **0**；122 个 cargo test result 全部 ok，**443 passed / 0 failed**；脚本自检通过；openspec **127 passed**（`evidence/HOST-50/ci-check.log`、`ci-check.exit`）。

## 3. 保留的失败/调试运行记录

- `run-1`：scp 被 Windows cmd AutoRun 输出破坏（失败）；
- `run-2`：脚本函数名错误（失败）；
- `run-3`：直连 Linux 入站超时（失败）；
- `run-4`：HOST-42 PASS 后 SSH reset（失败）；
- `run-5`：HOST-42 PASS，HOST-43 期间笔记本掉线（中断）；
- `run-6`：HOST-43/44 PASS（笔记本恢复在线）；
- `run-7`/`run-8`：未清理的旧反向隧道 + 瞬断导致 host42 后失败（保留失败日志，随后修复清理与重试）；
- `run-9`：三项 PASS（但发现隧道进程泄漏，随后修复清理）；
- `run-10`：host43 retrieve 瞬断失败（随后加入连接级重试）；
- `run-11`：三项 PASS 且无残留进程（最终干净证据）。
以上均保留在 `evidence/HOST-50/`，不把环境/脚本瞬断写成产品失败。

## 4. 边界与 NOT_RUN

- 本轮为真实跨机 LAN（经 SSH 反向隧道承载应用端到端 mTLS），不是直接 TCP 入站；真实 Notebook 无入站端口开放、未改笔记本系统设置。
- 真实断电/kill -9、ENOSPC/EIO、弱网/丢包/休眠/时钟回拨、附件25 容量演练、独立实现/独立安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；
- Windows 包为 HOST-47 构建（HOST-42～46 CLI 命令），Linux 服务端为当前 HOST-48 后代码；如需 Windows 二进制与当前源码完全一致，另重建 Windows 包。

## 5. 回退

删除 `evidence/HOST-50.md`、`evidence/HOST-50/`，还原 `scripts/dual-machine-acceptance.sh`/测试的 HOST-50 修订与 WORK/计划记录；不修改产品源码/schema/协议、历史证据或 `evidence/UI-GUIDE-01/`。
