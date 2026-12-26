# ADR-010 托管清理的受控内容擦除与诚实边界

- 日期：2026-12-26
- 状态：已采纳（HOST-17；本地受控存储清除物理字节，用户本地/其他设备副本仍诚实未验证）
- 范围：`HostingContentStore::erase_object`、`cleanup_hosting_assignment` 对 `hosting-objects` 受控字节的删除、失败/重试与剩余义务；对应 ADR-006 撤销清理边界、ADR-008 存储适配器决策、ADR-009 files101 本地模型
- 关联：`docs/adr/ADR-006-hosting-grant-boundaries.md`、`ADR-008-hosting-storage-adapter-decision.md`、`ADR-009-hosting-files101-local-model.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md`

## 问题

HOST-05/HOST-06 的清理只更新 `hosting.sqlite` 对象/副本元数据，明确留下 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED` 义务；本地 `FileHostingContentStore` 写到 `hosting-objects/objects/<object_id>.bin` 的受控字节在撤销/清理后仍留在磁盘。对受控存储来说，这既不必要，也让“停止托管”留下可被离线恢复的托管正文；同时不能因此声称删除了用户本地副本、已保存文件或其他设备上的副本。

## 决定

1. **受控存储端口增加显式擦除**
   - `HostingContentStore` 新增 `erase_object(data_dir, storage_ref) -> Result<bool, HostingContentStoreError>`：`Ok(true)` 表示本次删除受控字节，`Ok(false)` 表示引用已不存在，错误表示无法确认擦除。
   - `FileHostingContentStore` 复用严格 `storage_ref` 校验（仅 `objects/<32hex>.bin`），解析在数据目录 `hosting-objects` 下，通过真实 `std::fs::remove_file` 删除；`NotFound` 返回 `Ok(false)`，其他 IO/非法引用返回错误。不跟随外部路径，不删除 `files/output/` 或用户任意文件。

2. **清理的删除顺序与失败诚实**
   - `cleanup_hosting_assignment` 仅对已撤销/过期分配继续原有对象停止、副本元数据标记 `Removed` 与事件记录；每条受控副本在本地存储适配器仍合格时先调用 `erase_object`。
   - 返回值新增 `controlled_replicas_erased`：对每条已确认“已删除或已不存在”的受控副本计数；重放时同样确认已不存在，计数保持稳定。
   - 若任一受控副本擦除失败（真实 IO 错误或引用非法），或当前注入的存储适配器不满足严格撤销资格，则不调用不合格外部存储，不声称擦除完成：`remaining_obligations` 保留 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED`。修正条件后以同一 `operation_id` 重试会继续尝试擦除并清除该义务。
   - 即使受控字节已全部清除，清理仍返回 `complete=false`、`user_local_copies_removed=false` 与 `USER_LOCAL_COPIES_NOT_VERIFIED`；不删除、不验证也不声称删除发布者源文件、成员个人原件、已保存到 `files/output/` 的副本或其他设备副本。

3. **外部存储边界保持不变**
   - ADR-008 结论不变：当前不选择任何外部对象存储/CDN；不合格外部存储不参与读写，也不在清理时被调用擦除。未来外部适配器必须单独证明擦除/撤销传播与审计，不能复用本地路径语义。
   - 不修改原生 r2 协议、不改既有 `messages.db`/`files.sqlite` schema、不新增外部 crate；`hosting.sqlite` 仍为未发布 v1，无表结构变更。

## 影响

- 正面：撤销/清理后受控 `hosting-objects` 字节不再残留；失败与重试可观察、可恢复，不把本地删除冒充用户副本收回。
- 成本：`HostingContentStore` 增加一个明确方法，所有适配器实现与测试双需实现；清理循环对每条副本多一次本地删除尝试。
- 兼容：旧版本仍能读取清理后的 `hosting.sqlite` 元数据；物理擦除只作用于持有受控存储引用的本机文件。回退时不恢复已删除的受控字节，也不删除用户文件。

## 验证结果

- HOST-17 先写失败测试：`asend-core/tests/hosting_cleanup_erasure.rs` 2 项（清理删除受控 `hosting-objects` 字节但保留用户源文件/本地 SAVED 副本且重放稳定；真实删除失败保留义务并在重试后清除），实现前编译失败退出 **101**（缺 `controlled_replicas_erased`），见 `evidence/HOST-17/red-cleanup-erasure.log`。
- 另在 `asend-core/tests/hosting_storage_adapter.rs` 断言不合格外部存储清理不被调用擦除且义务保留。
- 完整命令/日志见 `evidence/HOST-17.md`；真实断电/满盘/ENOSPC/EIO、跨机撤销传播与外部存储/用户其他设备副本核实仍 `NOT_RUN`。

## 可逆退出

删除 `docs/adr/ADR-010-hosting-cleanup-controlled-erasure.md` 与 HOST-17 测试/证据；移除 kernel `HostingContentStore::erase_object`、`FileHostingContentStore::erase_object`、core `controlled_replicas_erased`/清理擦除调用与义务条件、桌面/CLI/UI 字段与文案、恢复 ADR-008 原清理说明及任务/计划/WORK 记录。不恢复已删除的受控字节，不删除任何用户文件，不修改既有数据库 schema。
