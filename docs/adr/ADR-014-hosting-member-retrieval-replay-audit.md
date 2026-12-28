# ADR-014 会员跨机取件持久 replay 与审计（HOST-48）

- 日期：2026-12-27
- 状态：已采纳（HOST-48 本地补齐：会员取件审计事件与持久 replay/避免重复带宽计费；不修改 wire/schema/依赖）
- 范围：在既有 HOST-43 会员取件 ND45 通道上复用 `hosting_remote_requests` 持久 replay 表与 `HostingEventKind::MemberAccess` 审计事件；对应 `cross-machine-contract-review.md` HOST-43 保留风险“未做成员取件审计事件/幂等 replay 表（只读取件重复会重新计入带宽账本）”
- 关联：`ADR-011-hosting-cross-machine-contract-proposal.md`、`ADR-013-hosting-platform-control-independent-approval.md`、`HOST-41` replay/schema、`HOST-43` 会员取件、`HOST-44` 带宽窗口账本

## 问题

HOST-43 的会员取件通道每次请求都会重新读取、校验并计费带宽，没有持久 replay/幂等记录，也没有向提供方租户审计记录成员取件；响应丢失或客户端重试同一 `operation_id` 会重复扣减 `GrantBandwidth` 1 秒窗口账本。HOST-41 已新增 `hosting_remote_requests` 表（schema v2），但此前只接入平台只读运营通道，未覆盖会员取件。HOST-43 评审明确把“成员取件审计事件/幂等 replay 表”列为保留风险；本卡在不改变 wire 格式、不新增数据库迁移、不修改 r2/X101 的前提下补齐本地边界。

## 决定

1. **复用既有持久 replay 表**：会员取件成功后将请求元数据（租户、operation_id、request_id、request_digest、replay_nonce、成功结果、公开修订/状态/期限）保存到既有 `hosting_remote_requests`，不新增表/列、不改 `hosting.sqlite` schema、不改既有 `messages.db`/`files.sqlite`。
2. **同操作幂等重放、异内容冲突**：
   - 同租户/operation_id 再次到达时，先检查时钟回拨（`created_ms` 倒退返回 `CLOCK_UNTRUSTED`）并用 `verify_replay` 校验 request_id/request_digest/nonce/结果；不一致或非成功记录返回 `OPERATION_CONFLICT`；
   - 同操作同内容重放仍重新执行完整授权、撤销/保留/降级/摘要校验，只跳过重复带宽扣减：不改变 `GrantBandwidth` 账本 `used_bytes`/`revision`/`updated_ms`；若已撤销返回 `HOSTING_ASSIGNMENT_REVOKED`，内容降级仍拒绝，绝不从缓存返回字节。
3. **会员取件审计**：新增 `HostingEventKind::MemberAccess`（文本值 `member_access`，无需 schema 迁移），成功取件写 `MEMBER_RETRIEVE_DELIVERED`，合法重放写 `MEMBER_RETRIEVE_REPLAYED`；事件仅包含公开对象 ID、成员主体、平台服务主体、租户、修订与结果码，不包含内容正文、路径、文件名、`storage_ref` 或密钥。
4. **保持 SAVED 独立屏障**：服务端 replay/审计只说明托管节点侧取件/重放事实，仍不推断会员保存；会员端仍需本地真实 `FILE_COMMIT_BARRIER_COMPLETED` 才会显示 `SAVED`；响应元数据继续固定 `member_saved=false`。
5. **边界与限制**：取件内容仍在客户端内存中缓冲、未实现流式落盘/断点续传/多源换票；replay/审计保存在内容流写出前，但带宽扣减/读取、replay 保存与审计追加不是单事务，崩溃窗口可能重复扣费或漏审计；真实双机/断电/弱网/并发重放/独立安全审计仍 `NOT_RUN`。

## 验证结果

- 先写失败测试 `hosting_remote_member::member_retrieval_replay_is_persisted_audited_no_double_bandwidth_and_still_checks_revocation`（实现前缺 `HostingEventKind::MemberAccess` 编译失败退出 101，`evidence/HOST-48/red-member-replay.log`）。
- 实现后定向测试、回归、architecture、fmt/clippy/openspec/diff-check 与全量 `ci-check.sh` 结果见 `evidence/HOST-48.md`。
- 真实双机 LAN、断电/弱网/并发重放/崩溃窗口/独立安全审计保持 `NOT_RUN`。

## 影响与可逆退出

- 仅增加纯领域事件枚举值、一个仅供 core 内部重放使用的无计费取件模式、replay/审计调用与测试；无新增依赖、网络、线程、schema 或协议变更，对包体/运行影响极小。
- 可逆退出：删除 `ADR-014`、`evidence/HOST-48*`、测试新增与 architecture 守卫，还原 `HostingEventKind::MemberAccess`、`retrieve_hosting_object_mode`/`retrieve_hosting_object_for_replay`、`record_hosting_member_access`、会员取件 replay/审计逻辑及 WORK/计划/评审增补；不触碰历史证据/`evidence/UI-GUIDE-01/`。
