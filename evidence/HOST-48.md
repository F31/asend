# HOST-48 会员取件持久 replay、审计事件与避免重复带宽扣减

2026-12-27，任务 **HOST-48**（补齐 HOST-43 评审保留风险：会员取件审计事件与幂等 replay 表，避免同一 operation 重放重复扣减带宽；不修改 wire/schema/依赖）。工作区含 HOST-19～HOST-47 未提交改动；未提交、未推送。

## 1. 目标与边界

- 复用 HOST-41 既有 `hosting_remote_requests` 表保存成功会员取件的公开元数据，不新增 schema/表/列；
- 同租户/operation_id 同内容重放重新执行授权/撤销/保留/降级/摘要校验，仅跳过重复 `GrantBandwidth` 扣减（`used_bytes`/`revision`/`updated_ms` 不变）；同操作异摘要返回 `OPERATION_CONFLICT`，时钟回拨返回 `CLOCK_UNTRUSTED`；撤销后同操作重放返回 `HOSTING_ASSIGNMENT_REVOKED`，不从缓存返回字节；
- 新增 `HostingEventKind::MemberAccess`（`member_access`）审计：成功取件写 `MEMBER_RETRIEVE_DELIVERED`，合法重放写 `MEMBER_RETRIEVE_REPLAYED`，仅公开 actor/服务主体/租户/对象 ID/修订/结果码，不含正文/路径/文件名/storage_ref；
- 保持 SAVED 独立屏障：服务端 replay/审计不替代会员本地 `FILE_COMMIT_BARRIER_COMPLETED`，元数据继续 `member_saved=false`；
- **诚实边界**：内容仍在客户端内存缓冲；带宽扣减/读取、replay 保存与审计追加不是单事务；未做并发压力、kill -9/断电/弱网、真实双机 LAN 或独立安全审计，均保持 `NOT_RUN`。

## 2. 红灯（test-first）

- 在 `crates/asend-core/tests/hosting_remote_member.rs` 新增 `member_retrieval_replay_is_persisted_audited_no_double_bandwidth_and_still_checks_revocation`；实现前缺 `HostingEventKind::MemberAccess` 编译失败退出 **101**（`evidence/HOST-48/red-member-replay.log`）。

## 3. 最小实现

- kernel `crates/asend-kernel/src/hosting.rs`：`HostingEventKind::MemberAccess`、文本 `member_access`、parse 往返；无 schema 迁移；
- core `crates/asend-core/src/app/hosting.rs`：
  - `retrieve_hosting_object` 转调 `retrieve_hosting_object_mode(request, true)`；新增 `pub(crate) retrieve_hosting_object_for_replay` 仅跳过带宽扣减，保留全部授权/撤销/保留/降级/内容摘要/写读前存储资格复核；
  - 新增 `pub(crate) record_hosting_member_access` 写 `MemberAccess` 审计事件（固定结果码 `MEMBER_RETRIEVE_DELIVERED`/`MEMBER_RETRIEVE_REPLAYED`）；
- core `crates/asend-core/src/hosting_remote_ops.rs`：`process_hosting_remote_member_request` 在校验与成员绑定后加载既有 replay 记录；存在则校验时钟回拨/`verify_replay`/成功结果，调用无计费 replay 取件并写重放审计；不存在则正常取件（真实扣带宽）后保存 `HostingRemoteRequestRecord` 与投递审计；冲突/失败不写成功审计；撤销/降级仍由真实取件路径拒绝；
- 文档：新增 `docs/adr/ADR-014-hosting-member-retrieval-replay-audit.md`；`cross-machine-contract-review.md` 追加第 10 节 HOST-48 评审记录与保留风险；architecture 新增守卫。

## 4. 测试与验证结果

- `hosting_remote_member` **5 passed**（`evidence/HOST-48/green-member-replay.log`）：新增测试验证首次取件写持久 replay 记录与 `MEMBER_RETRIEVE_DELIVERED` 审计、同请求网络重放成功且 `GrantBandwidth` 账本 `used_bytes`/`revision`/`updated_ms` 不变并写 `MEMBER_RETRIEVE_REPLAYED`、同操作异摘要 `OPERATION_CONFLICT`、时钟回拨 `CLOCK_UNTRUSTED`、撤销后重放 `HOSTING_ASSIGNMENT_REVOKED` 且不增加成功审计/不改账本；
- core 回归 `hosting_remote_member` 5 + `hosting_remote_ops` 4 通过（`core-regression.log`）；
- CLI 回归 `hosting_member_retrieve_cli` 1 passed（`cli-regression.log`）；
- kernel 回归 `hosting_domain` 4 + `hosting_remote_contract` 4 passed（`kernel-regression.log`）；
- architecture **40 passed**（`architecture.log`）；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 全量 `./scripts/ci-check.sh`：退出 **0**；122 个 test result 全部 ok，**443 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-48/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 内容流式落盘/断点续传/多源换票、并发同 operation 竞争压力、带宽/读取/记录/审计单事务原子化、真实 kill -9/断电/ENOSPC/EIO/弱网、真实双机 LAN HOST-42/43/44（笔记本 192.168.124.18 无响应）与独立安全审计仍 `NOT_RUN`；
- HOST-46 审批持久化/quorum/真实远程写·接管·租约回收仍 `NOT_RUN` 且保持 `NOT_FROZEN`；外部存储真实撤销传播、真实跨机 HOSTING ND、附件25 与 3.1 验收仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。

## 6. 回退方式

- 删除 `docs/adr/ADR-014-hosting-member-retrieval-replay-audit.md`、`evidence/HOST-48.md`、`evidence/HOST-48/`、`hosting_remote_member.rs` 新增测试与 architecture 新守卫；
- 还原 kernel `HostingEventKind::MemberAccess`、core `retrieve_hosting_object_mode`/`retrieve_hosting_object_for_replay`/`record_hosting_member_access`、会员取件 replay/审计逻辑及 `WORK.md`/计划/评审记录增补；
- 不修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。
