# HOST-49 SSH 驱动双机自动化验收脚本（HOST-42/43/44）

2026-12-27，任务 **HOST-49**（按推荐 SSH 驱动方案实现双机自动化验收：Linux 主机作为驱动端与 provider/platform 服务端，Windows 笔记本通过 SSH 执行短客户端命令；不实现产品协议变更、不自动改 Windows 防火墙/服务）。工作区含 HOST-19～HOST-48 未提交改动；未提交、未推送。

## 1. 目标与方向选择

- 目标：替代逐条拷贝命令，用一条命令上传/核验 Windows 包、启动 Linux 服务、经 SSH 在笔记本运行 Windows 客户端命令、收集两端日志/退出码/文件哈希并按案例保留证据。
- 方向：**Linux 服务端 + Windows 短客户端**：
  - 不需要在 Windows 笔记本开放入站测试端口/UDP 端口，避免反复加防火墙规则；
  - Windows 只执行 `hosting-member-retrieve`、`hosting-member-contribute-*`、`hosting-platform-remote-status/events` 等短命令；
  - Linux 侧负责 provider/platform fixture、mTLS 服务监听 `LISTEN:0`（自动分配端口）与本地日志；
  - Windows 端真实落盘 SAVED/个人原件哈希用 `Get-FileHash` 回传核对。
- 不在脚本内自动启用 SSH/防火墙或修改系统设置；一次性 OpenSSH Server/key 鉴权由用户按 `--help` 在笔记本上完成。

## 2. 交付物

- `scripts/dual-machine-acceptance.sh`（可执行）：
  - 参数：`--host --user --listen` 必填；`--port --key --package --local-cli --remote-dir --run-id --evidence-dir --cases --dry-run --help`；
  - `--cases` 支持 `host42,host43,host44`（默认三项），校验未知/重复 case；`--dry-run` 只打印计划与包哈希，不创建证据目录、不调用 SSH；
  - 真实运行：检查本地工具、`scp` 上传 Windows zip 与 PowerShell 端点 helper、远端 `Get-FileHash` 校验 zip 与 `asend-cli.exe`（若存在 `SHA256SUMS.txt`）、`Expand-Archive`、按 run-id 建立独立 Windows 目录；所有本地/远端输出写入 `--evidence-dir`；失败保留现场并通过 `summary.txt` 记录；
  - 远端 PowerShell 命令通过 UTF-16LE/base64 `-EncodedCommand` 执行，避免 cmd/PowerShell 引号转义差异；预处理 `$ProgressPreference='SilentlyContinue'`/`$ErrorActionPreference='Stop'` 并保留客户端退出码；
  - 本地服务用 trap 清理，端口使用 `LISTEN:0` 由 CLI ready 行解析，避免固定端口冲突；
  - 不自动删除 Windows 运行目录/数据文件；不复制私钥；日志只包含公开测试内容与公开参与方标识；
  - 案例覆盖：
    - `host42`：Linux 平台远程只读 serve + Windows 客户端 status/events/同操作 replay/错误服务主体拒绝；验证 payload 无秘密正文/`storage_ref`/源文件名、`remote_control_enabled=false`/`content_bytes_accessible=false`；
    - `host43`：Linux provider 删源后 Windows 取件 `state=SAVED`/`FILE_COMMIT_BARRIER_COMPLETED`、远端文件哈希与源一致、同操作 replay 同 transfer_id、目标已存在 `HOSTING_LOCAL_SAVE_FAILED` 且无 `member_saved=true`/哈希不变；
    - `host44`：Windows 成员未同意拒绝 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`、同意 ACTIVE、600 字节、超窗 5000 字节 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`、等待 1.2s 后累计 1200/revision 3、stop STOPPED、停后上传 `HOSTING_CONTRIBUTION_STOPPED`、远端个人原件哈希不变。
- `scripts/dual-machine-windows-endpoint.ps1`：
  - Windows 侧仅用于初始化新客户端数据目录并读取真实 `hosting-member-serve` ready 行中的 TLS endpoint；启动临时 `127.0.0.1:0` serve，超时/失败抛错，`finally` 强制停止进程并等待退出；不依赖复制证书/私钥；
  - 已在当前 Windows 宿主真实 PE 上 smoke（`evidence/HOST-49/windows-helper-smoke.log`：输出 `endpoint=f9ce...b8fd`，结束无残留 asend 进程）。
- `scripts/tests/dual-machine-acceptance-test.sh` + `scripts/ci-check.sh` 接入：
  - 先写红灯测试，驱动缺失退出 1（`evidence/HOST-49/red-script-test.log`）；
  - 绿灯验证 help、缺失 `--host/--user` 退出 2、未知 case/缺失 package 退出 2、dry-run 计划字段/包哈希、PATH 中放置 fail-fast 假 `ssh` 以确认 dry-run 不调用 SSH、且不创建证据目录；退出 0（`evidence/HOST-49/green-script-test.log`）；
  - 已加入 `scripts/ci-check.sh`，随全量回归执行。

## 3. 本地 smoke 与限制

- `evidence/HOST-49/dry-run.log`：使用当前 HOST-47 包实际执行 `--dry-run`，输出包 SHA-256 `068842a9...6d7f`、预期 CLI SHA-256 `9ee847f7...a9e4`、远端路径与步骤；未创建证据目录。
- `evidence/HOST-49/windows-encoded-ok.log` / `windows-encoded-fail.log` / `windows-encoded-hash.log` / `windows-encoded-hash-fail.log`：验证 `-EncodedCommand` 成功退出 0、客户端缺参退出 2、真实 `Get-FileHash` 返回包 CLI 哈希、缺失文件错误退出 1。
- 全量 `./scripts/ci-check.sh`：退出 **0**；122 个 cargo test result 全部 ok，**443 passed / 0 failed**；脚本自检 `dual-machine acceptance script tests passed`；openspec **127 passed**（`evidence/HOST-49/ci-check.log`、`ci-check.exit`）。
- **真实 SSH 双机运行 NOT_RUN/BLOCKED**：笔记本 `192.168.124.18` 当前离线；Windows OpenSSH Server 的启用、公钥写入、SSH 端口/防火墙限制尚未在笔记本执行，本代理也不自动修改笔记本系统设置。脚本的远程 `scp`/SSH 实机链路、真实双机 HOST-42/43/44 证据须在笔记本上线并配置 SSH 后执行：
  `./scripts/dual-machine-acceptance.sh --host 192.168.124.18 --user <windows-user> --key <key> --listen 192.168.124.5 --cases host42,host43,host44`
- 未执行：Windows OpenSSH 实机链路、反向/双向跨机测试、弱网/断电/容量/独立安全审计；这些保持 `NOT_RUN`。

## 4. 回退方式

删除 `scripts/dual-machine-acceptance.sh`、`scripts/dual-machine-windows-endpoint.ps1`、`scripts/tests/dual-machine-acceptance-test.sh`、`evidence/HOST-49.md`、`evidence/HOST-49/`，还原 `scripts/ci-check.sh` 中测试调用与 `WORK.md`/`implementation-plan.md` HOST-49 记录；不修改产品源码/schema/协议、历史证据或 `evidence/UI-GUIDE-01/`。

## 5. 真实联调后的传输适配（HOST-50）

真实笔记本环境发现 `HKLM\Software\Microsoft\Command Processor\AutoRun=chcp 65001` 会向 SSH/cmd 输出 `Active code page: 65001`，导致 `scp/sftp` 协议失败；且 WSL 镜像网络下 Windows 不能直接入站访问 `192.168.124.5`。脚本已改为：
- 使用 `ssh -N -R` 反向隧道 + 本机 `127.0.0.1` HTTP staging 传输 zip/helper/原件（Windows PowerShell WebClient 下载后校验哈希），不再依赖 scp/sftp；
- 每个测试服务只绑定 `127.0.0.1:0`，经临时 SSH 反向隧道转发到笔记本本机回环供 `asend-cli.exe` 连接，仍为真实跨机 LAN SSH 隧道承载端到端 mTLS；
- 新增 `transport=ssh-reverse-tunnel` dry-run 标记与相应测试断言；真实执行结果见 `evidence/HOST-50.md`（HOST-42 PASS，HOST-43/44 因笔记本掉线中断）。
