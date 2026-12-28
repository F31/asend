# HOST-52 真实双机 HOST-48 replay/冲突/撤销带宽账本验证

2026-12-27，任务 **HOST-52**：扩展 SSH 双机自动化脚本，在真实笔记本上验证 HOST-48 会员取件持久 replay 不重复扣减 `GrantBandwidth`、同 operation 异 nonce/摘要返回 `OPERATION_CONFLICT`，以及撤销 assignment 后同 operation 重放拒绝 `HOSTING_ASSIGNMENT_REVOKED`。无产品源码/schema/协议改动；未提交、未推送。

## 1. 实现（test-first）

- 先在 `scripts/tests/dual-machine-acceptance-test.sh` 要求 dry-run 计划包含 `verify_host48_replay_ledger` 步骤；旧脚本退出 1（`evidence/HOST-52/red-script-test.log`）。
- 脚本修改：
  - 新增本地只读 SQLite 查询函数 `member_bandwidth_ledger`，读取 provider `hosting.sqlite` 的 `hosting_resource_ledger`（`scope_kind=grant_bandwidth`、`scope_id=group_grant_id`）的 `used_bytes/revision/updated_ms/window_started_ms`；
  - HOST-43 首次取件后记录账本快照；同 operation 重放后断言账本完全相同（不重复扣费）；同 operation 不同 `--replay-nonce` 请求断言返回 `OPERATION_CONFLICT` 且账本仍不变；
  - HOST-44 完成后（若有 `host43`）记录新快照，停止本地 writer 锁、用 `hosting-revoke` 撤销 assignment（expected-revision 2 持久化 REVOKED），重启 member serve + 新反向隧道，同 operation 重放断言 `HOSTING_ASSIGNMENT_REVOKED`、无 `member_saved=true`、账本仍不变；
  - dry-run steps 增补 `verify_host48_replay_ledger`；脚本自检通过（`evidence/HOST-52/green-script-test.log`）。

## 2. 真实双机结果（evidence/HOST-52/run-2）

- SSH 反向隧道/HTTP staging/Windows 真实 `asend-cli.exe`（HOST-51 包 `d1b7a945...f9c7`）路径正常；无残留隧道/本地服务。
- **HOST-42 PASS**：status/events/replay/错误主体拒绝；
- **HOST-43 PASS**：源删除后取件 SAVED、落盘 SHA-256 `e6ee3d87...f0de` 与源一致、重放同 `transfer_id=4e4368e7...5115b`；`ledger_replay_unchanged=true`：
  - 首次取件后账本：`used_bytes=62 revision=1 updated_ms=1798382341827 window_started_ms=1798382341827`；
  - 同操作重放后、异 nonce 冲突后账本完全相同（`local-member-ledger43-before-replay.log` / `after-replay.log` / `after-conflict.log`）；
- **HOST-44 PASS**：同意/带宽窗口/stop/停后拒绝/个人原件 `dd3cbe...f206` 不变；
- **HOST-43 撤销后重放 PASS**：`hosting-revoke` 成功 `state=REVOKED`；重启 member serve 后同 operation 返回 `HOSTING_ASSIGNMENT_REVOKED`、无 SAVED；撤销前后账本均为 `used_bytes=600 revision=4 updated_ms=1798382355558 window_started_ms=1798382355558` 不变（包含 HOST-44 三次上传后的账本快照）。
- 首次开发运行 `run-1`：HOST-42/43/44 与 ledger replay/conflict 已通过，但撤销步骤因本地 CLI writer 锁失败（`data directory is already in use`），保留失败日志；修复为停 serve→撤销→重启 serve 后 `run-2` 全通过。

## 3. 边界与门禁

- 仅本地 SQLite 只读快照用于测试断言；未修改产品 schema/协议/源码，未修改笔记本系统设置；
- 真实断电/kill -9、ENOSPC/EIO、弱网/休眠/时钟回拨、附件25 容量演练、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。
- 最终全量 `./scripts/ci-check.sh`：退出 **0**；122 个 cargo test result 全部 ok，**443 passed / 0 failed**；脚本自检通过；openspec **127 passed**（`evidence/HOST-52/ci-check.log`、`ci-check.exit`）；`git diff --check` 通过。

## 4. 回退

删除 `evidence/HOST-52.md`、`evidence/HOST-52/`，移除脚本的 HOST-48 账本/冲突/撤销验证增补与测试断言，还原 `WORK.md`/计划记录；不修改产品源码/schema/协议、历史证据或 `evidence/UI-GUIDE-01/`。
