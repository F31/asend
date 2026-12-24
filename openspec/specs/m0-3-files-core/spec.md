# m0-3-files-core Specification

## Purpose
TBD - created by archiving change m0-3-files-core. Update Purpose after archive.
## Requirements
### Requirement: 文件清单与摘要
系统 MUST 校验单顶层文件/目录、连续 file_id、路径相对安全且升序、显式父目录、块长 1～4 MiB、总量 ≤1 TiB；manifest_id MUST 按序拼接 4 字节大端长度与 Entry 原始体后作 BLAKE3-256；final_digest MUST 为 manifest_id 与各普通文件 32 字节 BLAKE3 摘要顺序拼接后再作 BLAKE3-256，空文件参与、目录不参与。

#### Scenario: 摘要与非法清单
- **WHEN** 构建合法/非法清单并计算摘要
- **THEN** 合法清单得到稳定 manifest_id/final_digest；非法 id/路径/父目录/顺序/块长被拒绝

### Requirement: 块顺序、去重与完成屏障
接收方 MUST 要求块偏移按块长对齐、非末块满块、末块可短；同位置同内容幂等忽略；同位置异内容 `IdConflict` 并 FAILED；跳块 `OutOfOrder` 并 PAUSED；摘要不符 `BlockHashMismatch` 并暂停，连续三次终止；缺块不得进入 READY；READY 前 COMMIT 返回 INVALID_STATE。

#### Scenario: 屏障前拒绝提交
- **WHEN** 缺块或未 DATA_END/READY 时提交
- **THEN** 拒绝且不发布；完整覆盖后进入 READY，摘要不符 `FinalDigestMismatch` 并 FAILED

### Requirement: 提交与崩溃对账
提交 MUST 先持久化 COMMITTING 意图并复算摘要，原子 rename 发布后持久化 SAVED 才回显原 Commit 字段；目标已存在 MUST 拒绝覆盖；中断的 WRITING 重开转 PAUSED 并保留检查点，RESUME 校验代次、递增并返回缺失区间；改名前后崩溃与丢失 SAVED MUST 重开后对账为 SAVED 或 PARTIAL，重复提交返回原 SAVED。

#### Scenario: 改名前后崩溃
- **WHEN** 在 INTENT、PUBLISHED 后分别模拟崩溃并重开 recover
- **THEN** 暂存完整时完成发布并 SAVED；已发布则直接 SAVED；无法证明时 PARTIAL；重复提交幂等

