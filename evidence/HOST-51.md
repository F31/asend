# HOST-51 当前源码 Windows x64 包刷新与 SSH 真实双机最终复跑

2026-12-27，任务 **HOST-51**：将 Windows x64 发布包刷新到包含 HOST-48 后端事件/replay 改动的当前源码二进制，并用 HOST-49 SSH 自动化脚本在真实笔记本上复跑 HOST-42/43/44 全流程。无产品源码/schema/协议改动；未提交、未推送。

## 1. 构建与包刷新

- 执行 `target/win-build.bat`（VS2022 MSVC + Windows cargo 1.100.1，`CARGO_INCREMENTAL=0`，`target/native-win-release`）；`cargo build --release -p asend-cli -p asend-desktop --locked --offline -j 1` 输出 `Finished release profile in 0.36s`（增量构建已是最新，退出 **0**，`evidence/HOST-51/build-msvc-release.log`、`build-msvc-release.exit`）。
- 核对 `native-win-release` 产物时间与哈希：`asend-cli.exe` SHA-256 `d1b7a945271d15de5f4fc6de0386d39662ba2b853639bff695a67ddff4d8f9c7`（包含 `MEMBER_RETRIEVE_REPLAYED` 等 HOST-48 字符串）、`asend-desktop.exe` `d49138daea482161e54673dac9f22c24cb7cd741755ef75e31f8564352fdc57d`；与 HOST-47 包哈希不同。
- 更新 `target/hosting-plan-b-windows-x64/`、`SHA256SUMS.txt` 与 `target/hosting-plan-b-windows-x64.zip`：
  - `asend-cli.exe` `d1b7a945...f9c7`
  - `asend-desktop.exe` `d49138da...c57d`
  - `vcruntime140.dll` `d5e4d9a3...9066`（不变）
  - zip `6a3b740199be0b80128a4a2f78b37fb61c2714392db1253c449dc8f5e6118ff4`
  - 详见 `evidence/HOST-51/package-sha256.log`；Windows PE `capabilities` 退出 0（`cli-capabilities.log`）。

## 2. SSH 真实双机复跑（evidence/HOST-51/run-1）

- 命令：`scripts/dual-machine-acceptance.sh --host 192.168.124.18 --user lenovo --key /root/.ssh/id_ed25519 --cases host42,host43,host44 --run-id host51-final --evidence-dir evidence/HOST-51/run-1`，退出 **0**。
- 远端 zip SHA-256 `6a3b7401...ff4` 与 CLI `d1b7a945...f9c7` 校验通过（真实 SSH 反向 HTTP 隧道上传/校验/解压；`remote-package-hash.log`、`remote-cli-hash.log`）。
- **HOST-42 PASS**：status `result=success code=HOSTING_REMOTE_OK` 公开摘要无 secret/storage_ref/文件名；重放 `payload=-`；events `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ`；错误主体 `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`。
- **HOST-43 PASS**：删源后取件 `state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`；Windows 落盘 SHA-256 `e6ee3d87a1f74acb38172652b84eadb14efb427d434616bcea74ec5cfdd2f0de` 与源一致；同操作重放同 transfer_id `4e4368e702ef6b0b8e1e2d336755115b`；目标存在失败无 SAVED。
- **HOST-44 PASS**：无同意拒绝 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`；同意 ACTIVE；600B 成功；5000B 超窗 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`；等待 1.2s 后累计 1200B/revision3；stop STOPPED/revision4；停后拒绝 `HOSTING_CONTRIBUTION_STOPPED`；个人原件 SHA-256 `dd3cbecfd05fb1abf7c2cc46e8a57e0f2b6320086f2f8d3e982f81a36869f206` 不变。
- 结束后无残留 SSH 反向隧道/本地服务进程；`summary.txt` 三项 PASS，日志见 `evidence/HOST-51/run-1/`。

## 3. 边界与门禁

- 真实跨机流量经 SSH 反向隧道承载应用端到端 mTLS；无 Windows 入站测试端口、未修改笔记本注册表/防火墙。
- 真实断电/kill -9、ENOSPC/EIO、弱网/休眠/时钟回拨、附件25 容量演练、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。
- 本卡未改产品源码/schema/协议；HOST-50 全量 `ci-check`（122 test result、443 passed/0 failed、openspec 127）仍是当前源码基线；本卡文档更新后 `openspec validate --all --strict` 与 `git diff --check` 通过（`evidence/HOST-51/`）。

## 4. 回退

删除 `evidence/HOST-51.md`、`evidence/HOST-51/`，恢复 HOST-47 包文件或重新构建，还原 `WORK.md`/`implementation-plan.md` HOST-51 记录；不改产品源码/schema/协议、历史证据或 `evidence/UI-GUIDE-01/`。
