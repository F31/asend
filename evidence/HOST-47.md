# HOST-47 Windows x64 包重建与 HOST-42/43/44 本机回环冒烟 / 真实双机 LAN 阻塞记录

2026-12-27，任务 **HOST-47**（按建议优先级推进：重建包含 HOST-42～46 新命令的 Windows x64 原生 MSVC 发布包，验证新远程命令并尝试真实双机 LAN 验收）。基线 `3140687`（工作区含 HOST-19～HOST-46 未提交改动）；无产品源码/schema/协议改动；未提交、未推送。

## 1. 目标与边界

- 目标：重建 Windows x64 包使 `hosting-platform-remote-serve/status/events`、`hosting-member-serve/retrieve`、`hosting-member-contribute-enable/upload/stop` 等 HOST-42～46 命令进入可拷贝包，随后在真实双机 LAN（当前主机 `192.168.124.5` ↔ Windows 笔记本 `192.168.124.18`）验收 HOST-42/43/44。
- 实际结果：Windows 原生 MSVC 发布包重建成功；当前 Windows 宿主通过 WSL interop 运行真实 Windows PE 进程完成无外部可执行包依赖的本机回环冒烟；笔记本 `192.168.124.18` 在当前局域网无响应（ping 100% 丢包、ARP `INCOMPLETE`），且当前代理无法代替笔记本执行命令，**真实双机 LAN HOST-42/43/44 验收保持 BLOCKED/NOT_RUN**，不将本机回环冒充双机。
- 边界：本机冒烟为同一 Windows 宿主的两个 Windows 原生进程经 `127.0.0.1` 回环通信；不是跨机、不是真实外部存储/CDN、不是平台远程写/接管、不是断电/弱网/容量演练。

## 2. Windows x64 原生 MSVC 包重建

- 使用临时脚本 `target/win-build.bat`（非产品源码）：VS2022 Community `vcvars64.bat` + `E:\projects\nai\target-windows\tool-cache\cargo\bin\cargo.exe build --release -p asend-cli -p asend-desktop --locked --offline -j 1`，`CARGO_INCREMENTAL=0`，`CARGO_TARGET_DIR=E:\projects\asend\target\native-win-release`；退出 **0**（11m29s，`evidence/HOST-47/build-msvc-release.log`、`build-msvc-release.exit`）。
- 更新 `target/hosting-plan-b-windows-x64/` 与 `target/hosting-plan-b-windows-x64.zip`：
  - `asend-cli.exe` 8.9M SHA-256 `9ee847f737605999d605d4269d8ce40af22d4289359c238a33d648198341a9e4`
  - `asend-desktop.exe` 11M SHA-256 `599196404b849d605215777f2b832c6088045cd34fed34c175e660a8eecb50db`
  - `vcruntime140.dll` SHA-256 `d5e4d9a3e835fa679450145d6a7d94e36573a509317111904d9b3712c30d9066`
  - `hosting-plan-b-windows-x64.zip` SHA-256 `068842a92075ec1327214f7f20b216cebbb65d545776d809900eca58c8561d7f`
  - 详见 `evidence/HOST-47/package-sha256.log`、包内 `SHA256SUMS.txt`。
- 真实 Windows PE 冒烟（WSL interop 直接执行 `.exe`）：`capabilities` 退出 0（`cli-capabilities.log`）、`desktop capabilities` 退出 0（`desktop-capabilities.log`）、`config-check` 退出 0（`cli-config-check.log`）；新命令缺参均打印正确 usage 并退出 2（`cli-remote-serve-usage.log`、`cli-member-serve-usage.log`、`cli-member-retrieve-usage.log`、`cli-member-contribute-usage.log`），证明新命令已编入包内二进制。

## 3. 本机 Windows 原生实际流程冒烟（明确非双机）

### 3.1 HOST-43/44 成员取件 + 本地 SAVED + 协传控制/限速

- 在 `E:\projects\asend\target\win-accept-47` 创建独立 provider/member 数据目录；全部命令由真实 `asend-cli.exe` Windows PE 进程执行（WSL interop 调度），通信经 Windows `127.0.0.1` 回环真实 mTLS/`asend-hosting/1`。
- 结果：
  - `group-save` + `hosting-setup` 真实 `file` 导入发布 PUBLISHED（`win-loopback-setup.log`，object_id `38b7b214b73031fb88c49378e03bf1b4`），删除 provider 源文件；
  - Windows `hosting-member-serve` 就绪（`win-loopback-member-serve.log`，`remote_control=NOT_FROZEN`）；
  - Windows `hosting-member-retrieve` 输出 `state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED delivered_bytes=74`（`win-loopback-retrieve.log`），成员落盘文件 `cmp` 与源一致（`win-loopback-saved-sha256.log`）；同 operation 重放仍 SAVED（`win-loopback-retrieve-replay.log`）；目标已存在时返回 `HOSTING_LOCAL_SAVE_FAILED` 且不输出 `member_saved=true`（`win-loopback-retrieve-blocked.log`）；
  - 未同意 enable 返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`（`win-loopback-contrib-no-consent.log`）；同意 enable 后 ACTIVE（`win-loopback-contrib-enable.log`）；上传 600 成功（`win-loopback-contrib-upload-1.log`）；立即上传 5000 返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`（`win-loopback-contrib-upload-2.log`）；等待 1.2s 后上传 600 成功累计 1200/revision 3（`win-loopback-contrib-upload-3.log`）；stop expected-revision 3 后 STOPPED/revision 4（`win-loopback-contrib-stop.log`）；停后上传返回 `HOSTING_CONTRIBUTION_STOPPED`（`win-loopback-contrib-upload-after-stop.log`）；成员本地个人原件 SHA-256 保持不变（`5b2bf7567d777f83a1c6aedc9e33f8ab49f2bd38bf4483b32832b6713a6479c9`）。
- 证据：`evidence/HOST-47/win-loopback-*.log`、`win-member-id-serve.log`。此结果仅证明重建 Windows PE 的命令可运行与本地回环协议路径，**不证明真实双机 LAN**。

### 3.2 HOST-42 远程只读平台运营通道

- 在 `target/win-accept-47/platform-server` 与 `platform-client` 创建独立平台租户数据目录；Windows PE `hosting-platform-remote-serve` 就绪（`win-platform-remote-serve.log`，`remote_control=NOT_FROZEN content_access=false`）。
- Windows PE `hosting-platform-remote-status` 返回 `result=success code=HOSTING_REMOTE_OK`，公开 payload 含对象 ID/租户/租约/结果码与诚实 `remote_control_enabled=false`，未泄露秘密正文、`storage_ref` 或源文件名（`win-platform-status.log`）；同 operation 重放 `payload=-`（`win-platform-status-replay.log`）；`hosting-platform-remote-events` 返回 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ` 审计且无秘密正文（`win-platform-events.log`）；错误服务主体返回 `result=rejected code=HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`（`win-platform-unauthorized.log`）。
- 证据：`evidence/HOST-47/win-platform-*.log`。同样仅本机回环，不证明真实双机 LAN。

## 4. 真实双机 LAN 状态（BLOCKED/NOT_RUN）

- 当前主机 `eth5` 地址 `192.168.124.5/24`；对笔记本 `192.168.124.18` 执行 `ping -c 1 -W 2` 退出 **1**（100% packet loss），`ip neigh show 192.168.124.18` 为 `INCOMPLETE`（`evidence/HOST-47/laptop-reachability.log`）。
- 当前环境无法登录/控制笔记本，也不能代替笔记本安装新 zip、核对哈希或执行服务端命令；因此 **HOST-42/43/44 真实双机 LAN 取证保持 `BLOCKED/NOT_RUN`**，未生成任何双机通过声明，未修改笔记本文件/防火墙/数据。
- 下一步具备笔记本在线条件后的最小动作（保持独立双机证据，不覆盖本机证据）：
  1. 将新 `hosting-plan-b-windows-x64.zip`（SHA-256 `068842a9...6d7f`）解压到笔记本，核对 `asend-cli.exe` `9ee847f7...a9e4` 与 `asend-desktop.exe` `59919640...50db`；
  2. 在笔记本放行/确认 TCP 监听端口并运行新命令（provider `hosting-member-serve`/`hosting-platform-remote-serve`），当前主机通过 `192.168.124.18:<port>` 运行对应 client 命令，分别保存双机日志、双方哈希/落盘校验与撤销/错误负向；
  3. 若需平台服务主体 CLI，两端分别保留独立数据目录与固定身份指纹，不复制 `bindings.json`/`cert.der`/`key.pem`/SQLite 数据库。

## 5. 验证与门禁

- 产品源码/schema/协议在本卡未改；HOST-46 后全量 `./scripts/ci-check.sh` 退出 0（122 test result、440 passed / 0 failed、openspec 127）仍为当前源码基线。
- 本卡文档/计划/WORK 更新后运行 `openspec validate --all --strict`（127 passed、退出 0）与 `git diff --check`（退出 0）（见 `evidence/HOST-47/openspec.log`、`diff-check.log`）。
- 未改 `reference/`、历史证据、`evidence/UI-GUIDE-01/`；未提交、未推送。

## 6. 回退方式

- 删除 `evidence/HOST-47.md`、`evidence/HOST-47/`，移除 `WORK.md`/`implementation-plan.md` HOST-47 记录；
- 恢复旧 Windows 包可重新用 HOST-33 构建产物或按需重建；本卡未改产品源码/schema/协议，不需要代码回退；删除 `target/win-build.bat`、`target/win-accept-47/` 与重建包即可移除本机构建产物。
