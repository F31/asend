# HOST-22 成员本地保存失败后的诚实状态与同操作重试恢复（HOST 2.3 失败/恢复边界）

2026-12-27，任务 **HOST-22**（补齐 HOST 2.3 失败/恢复边界：成员 files101 本地保存在真实目标冲突失败后，不得产生虚假 SAVED；排除阻塞后同一 operation id 应可重试恢复，同时不同文件名/清单仍拒绝）。基线 `3140687`（工作区含 HOST-19/HOST-20/HOST-21 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

`AppService::save_hosting_object_local` 在发现同 operation id 已存在 transfer 记录时，只要不是已 `SAVED` 且匹配的记录，就一律返回 `HOSTING_LOCAL_SAVE_CONFLICT`。当一次本地保存因真实目标文件冲突（`publish_staged` 返回 `TargetExists`，transfer 被置为 `Failed`）失败后：

- 失败本身是诚实的（不产生 SAVED，不覆盖原目标文件）；
- 但排除阻塞后，用户用同一 operation id 重试会永久得到 `HOSTING_LOCAL_SAVE_CONFLICT`，无法恢复；与 HOST-17 清理同操作重试恢复语义不一致。

同时既有校验只比较主体/字节数，未比较 transfer 清单（文件名等），存在同 operation id 在失败后改文件名重绑定的风险。

## 2. 红灯与实现

### 红灯

在 `crates/asend-core/tests/hosting_files101.rs` 新增真实行为测试：

- `member_local_save_failure_is_not_saved_and_retries_same_operation_after_obstruction_removed`：
  - 导入真实托管对象后删除源文件，预置 `files/output/retry-copy.bin` 真实目标文件阻塞；
  - 首次保存期望 `HOSTING_LOCAL_SAVE_FAILED`，原目标文件字节不变、transfer 为 `Failed`、`saved_evidence=false`、无 `SAVED` 文件/托管事件；
  - 同 operation id 改文件名期望 `HOSTING_LOCAL_SAVE_CONFLICT` 且不生成新文件；
  - 删除阻塞文件后同 operation id 重试期望真实 `SAVED`、输出字节一致、仅一条 SAVED 事件、重放幂等。
- 修复前在重试处失败退出 **101**：返回 `HOSTING_LOCAL_SAVE_CONFLICT`（`evidence/HOST-22/red-save-retry.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs` `save_hosting_object_local`：
  - 读取既有 transfer 时同时通过 `TransferOperations::manifest` 读取已持久化清单，与本次按 operation id/文件名/大小构建的 `FileManifest` 比对；
  - 主体、端点、会话、字节数或清单任不一致返回 `HOSTING_LOCAL_SAVE_CONFLICT`，不重绑定、不覆盖目标；
  - 已 `SAVED` 且 `saved_evidence` 的记录仅返回原结果（若缺失最终摘要则报内部损坏，不假成功）；
  - 清单一致但上次 `Failed`/未完成的记录允许继续执行既有 `retrieve_hosting_object` + `save_local_object` 真实暂存/逐块摘要/整文件摘要/发布重命名/SAVED 落盘路径，成功后返回 SAVED；
  - 不绕过带宽/授权/摘要/文件提交屏障，不改数据库 schema、协议、CLI/UI 或外部依赖。
- `docs/adr/ADR-009-hosting-files101-local-model.md`：更新同 operation id 重放/冲突说明并补充 HOST-22 第 6 节。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_files101 --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-22/green-files101.log`）。
- 定向回归：`hosting_files101`（4）、`hosting_contribution_lifecycle`（2）、`hosting_revocation_recovery`（2）全部通过（`evidence/HOST-22/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-22/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-22/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-22/ci-check.log`、`ci-check.exit`）；**111 个测试结果合计 384 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-22/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次失败由真实文件提交屏障的 `TargetExists` 触发（预置目标文件），验证失败诚实状态与同操作重试恢复；不是 ENOSPC/EIO/真实断电/权限 ACL 演练。
- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地负向/撤权/恢复/失败边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` `save_hosting_object_local` 既有 transfer 检查与重试分支
- `crates/asend-core/tests/hosting_files101.rs` 新增测试函数
- `docs/adr/ADR-009-hosting-files101-local-model.md` HOST-22 说明
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-22/`、`evidence/HOST-22.md`

不改数据库 schema，不删除历史记录/用户文件/已保存文件，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19/HOST-20/HOST-21 改动。
