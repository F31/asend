# HOST-55 Windows x64 包刷新（含 HOST-53/54 原子提交改动）

2026-12-28，任务 **HOST-55**：将 Windows x64 Plan B 发布包刷新到 HOST-53/54（会员取件/平台只读 replay 与审计单事务）之后的当前源码二进制。无产品源码/schema/协议改动；未提交、未推送。

## 1. 构建与包刷新

- `target/win-build.bat`（VS2022 MSVC + Windows cargo 1.100.1，`CARGO_INCREMENTAL=0`，`native-win-release`）重新编译 `asend-kernel`/`asend-core`/`asend-store-sqlite`/`asend-cli`/`asend-desktop`，退出 **0**（1m37s，`evidence/HOST-55/build-msvc-release.log`、`build-msvc-release.exit`）。
- 更新 `target/hosting-plan-b-windows-x64/`、`SHA256SUMS.txt` 与 `target/hosting-plan-b-windows-x64.zip`：
  - `asend-cli.exe` `fc91448cf4e81bc1b922a8d86039b2d2e77557a7ad915aaaf8722737c1159faa`
  - `asend-desktop.exe` `258f387b92dc267282464b21d2446fc099ebea924f3b9f2c624c633985813b82`
  - `vcruntime140.dll` `d5e4d9a3...9066`（不变）
  - zip `00227c21d57df19d54b2c382095005e01302bc66e53b806b4705e7ec6810d9c5`
  - 详见 `evidence/HOST-55/package-sha256.log`（含源/二进制 mtime 顺序）。
- 冒烟：Windows PE `capabilities` 退出 0（`cli-capabilities.log`）；`dual-machine-windows-endpoint.ps1` 使用新 `asend-cli.exe` 启动真实 Windows member-serve 并输出 endpoint 后正常停止（`windows-helper-smoke.log`，无残留 asend 进程）；SSH 自动化 `--dry-run` 读取新包/CLI 哈希、计划 `transport=ssh-reverse-tunnel` 与 `verify_host48_replay_ledger`，未创建证据目录（`dry-run.log`）。

## 2. 新网络环境真实双机复跑（10.0.0.142）

- 网络变化：当前 Linux 主机新地址 `10.0.0.184`，笔记本新地址 `10.0.0.142`（旧 `192.168.124.18` 离线）；笔记本防火墙 SSH 放行更新为 `10.0.0.184` 后 SSH 公钥登录成功。
- 使用 SSH 反向隧道自动化脚本在新网络执行 `--host 10.0.0.142 --user lenovo --key /root/.ssh/id_ed25519 --cases host42,host43,host44 --run-id net-10-0-0-142 --evidence-dir evidence/HOST-55/run-10-0-0-142`，退出 **0**：
  - 远端包 SHA-256 `00227c21...d9c5` 与 CLI `fc91448c...9faa` 校验匹配；
  - **HOST-42 PASS**（Linux 服务端含 HOST-54 原子提交改动，Windows 客户端新包）：status/events/replay/错误服务主体拒绝，无敏感泄露；
  - **HOST-43 PASS**：删源取件 SAVED、Windows 落盘 SHA-256 `e6ee3d87...f0de` 与源一致、账本重放不变；HOST-48 冲突回放不变；
  - **HOST-44 PASS**：同意/带宽窗口/stop/停后拒绝/个人原件 `dd3cbe...f206` 不变；
  - **HOST-43 撤销后重放 PASS**：`HOSTING_ASSIGNMENT_REVOKED`，撤销前后账本 `used_bytes=600 revision=4 updated_ms=1798422537089` 不变；
  - 结束后无残留 SSH 反向隧道/本地服务；日志 `evidence/HOST-55/run-10-0-0-142/`、`run-10-0-0-142-script.log`。
- HOST-54 真实双机回归通过本次新网络复跑完成；此前离线时的失败记录保留在 `evidence/HOST-54/run-real/`（环境不可达，不是产品失败）。
- 真实断电/kill -9、ENOSPC/EIO、弱网/休眠/时钟回拨、附件25 容量演练、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。

## 3. 门禁与回退

- 本卡无产品源码/schema/协议改动；HOST-54 全量 `ci-check`（122 test result、448 passed/0 failed、openspec 127）是对应当前源码基线；本卡文档/包更新后 `openspec validate --all --strict`、脚本自检与 `git diff --check` 结果见 `evidence/HOST-55/`。
- 回退：删除 `evidence/HOST-55.md`、`evidence/HOST-55/`，恢复上一版 Windows 包或重新构建，还原 WORK/计划 HOST-55 记录；不改产品源码/schema/协议、历史证据或 `evidence/UI-GUIDE-01/`。
