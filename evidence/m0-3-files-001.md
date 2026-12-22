# M0.3 文件清单、块、完成屏障与提交恢复（核心）

- 日期：2026-12-22
- 范围：M0.3 本地文件传输核心（目录清单与摘要、块校验/去重/冲突、完成屏障、提交/改名/SAVED、中断与改名前后崩溃对账）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；新增 `blake3 1.8.9`，准入见 `docs/adr/ADR-004-m03-blake3.md`
- 边界：**本卡未接入 Frame 20～34 网络控制帧与 D 通道 TLS 会话；双机/真实断电/Windows 仍 NOT_RUN。** 核心状态机与文件/SQLite 事务在进程内及重开管理器下验证。

## 变更文件

- 新增 `crates/asend-core/src/files.rs`（`FileManifest`/`ManifestEntry`、BLAKE3 摘要、`FileManager` 传输状态、暂存写入、完成屏障、提交阶段、恢复对账）
- 修改 `crates/asend-core/Cargo.toml`、`Cargo.lock`（`blake3` 依赖）
- 修改 `crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/m0_3_files.rs`、`docs/adr/ADR-004-m03-blake3.md`
- 更新 `WORK.md` 与 OpenSpec M0.3 变更

## 失败到通过记录

1. 先写 `crates/asend-core/tests/m0_3_files.rs`，运行 `cargo test -p asend-core --test m0_3_files`，退出 101：`asend_core::files` 不存在（文件传输核心尚未实现）。
2. 首轮实现后 4 个测试全失败：`ManifestEntry::new` 过早拒绝测试中用于验证 build 的非法目录/kind；空文件未在暂存区建占位导致完成屏障 `MissingBlock`。改为由 build 统一校验并让 open_data 创建目录与空文件占位，同时完成屏障对空文件按空内容计算摘要。
3. 修正 clippy（类型别名、`is_multiple_of`、相同分支、未用变量、`&Path` 参数）后通过；最终 `cargo test --workspace --locked` 退出 0：45 个测试通过（m0_3_files 4、m0_2 5、a06 4、delivery 4、business 7、pairing 10、wire 10、contract_vectors 1）。

## 覆盖内容

- 清单与摘要（P06/P08）：
  - 单顶层文件或目录，`file_id` 从 1 连续，kind=1/2，目录 size=0；路径相对、无空段/点段/绝对/反斜杠/NUL，UTF-8 字节升序、显式父目录存在、共享单一根。
  - `block_bytes` 1～4 MiB，条目数 1～120,000，总字节受检加法且 ≤1 TiB。
  - `manifest_id = BLAKE3(依次 4 字节大端长度 + Entry 原始体)`；`final_digest = BLAKE3(manifest_id || 各普通文件 32 字节 BLAKE3 摘要...)`，空文件参与、目录不参与；`BLOCK.digest=BLAKE3(data)`。
- 块与屏障（P08/P09）：
  - 非最终块必须满块、偏移对齐、末块可短、偏移+长度不超文件；重复同内容幂等忽略、不推进；同偏移异内容 `IdConflict` 并 `FAILED`；跳块 `OutOfOrder` 并 `Paused`；摘要不符 `BlockHashMismatch`（连续 3 次终止，测试覆盖一次暂停）。
  - DATA_END 前缺块/大小不符 `MissingBlock` 转 `Paused`；完整覆盖且检查点落盘后进入 READY；READY 前提交返回 `InvalidState`；最终摘要与复算不符 `FinalDigestMismatch` 并 `Failed`。
- 提交与崩溃对账（P07.1/P09）：
  - 提交意图先持久化 COMMITTING/INTENT，再从暂存文件独立复算 final_digest；publish 以原子 rename 发布顶层文件/目录；只有 PUBLISHED 后 `commit_finish` 才置 SAVED 并返回原 Commit 四字段（transfer_id、manifest_id、final_digest、route_epoch）。
  - 改名前后崩溃：INTENT 阶段重开 `recover` 校验暂存摘要后完成发布转 SAVED；PUBLISHED 后未写 SAVED（丢失 SAVED 回执）重开 `recover` 直接对账为 SAVED；重复提交返回原 SAVED，不重复建目标。
  - 接收中断：WRITING 重开 `recover` 转 PAUSED，保留已确认块检查点；`resume(last_epoch)` 校验代次（过时 `StaleEpoch`）、代次递增并返回缺失区间 `(file_id, confirmed_end, size)`，`accept_resume`+`open_data` 后可续传剩余块，最终文件内容完整。
  - 目标已存在时 `publish_rename` 返回 `TargetExists`，不覆盖原文件；目录/空文件结构正确发布。
- 存储：SQLite `transfers`/`transfer_files` 表（transfer key = local,origin,endpoint,transfer；含状态、代次、检查点、提交阶段）；写块先 fsync 暂存文件再短事务更新 `confirmed_end`；测试用重开 `FileManager` 模拟进程重启。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 45 通过（含 m0_3_files 4） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- **未接入 Frame 20～34（Offer/Manifest/Accept/Open/Block/DataEnd/DataReady/Commit/SAVED/Status/Resume/ResumeState/Cancel/State）到协议编解码与业务/数据 TLS 会话（`asend-data/1`）**；当前为 `FileManager` 状态机与文件/SQLite 核心，下一步 M0.3 网络接入卡完成端到端。
- 未实现票据 60 秒一次性消费与三次失败作废、并发不同 RESUME 的 BUSY、同 resume_id 重发不变代次、30/60 秒超时器、取消/拒绝竞争完整矩阵。
- 未做真实 NFC 规范化（仅拒绝明显非法路径段）、平台 K06 安全限制、Windows x64、真实断电/介质耐久与双机验收。
- 未实现 M0.4 混合负载/过载/撤权退出；未做独立实现互通。
- 回退：删除 `files.rs`、`m0_3_files.rs`、`blake3` 依赖与 ADR，恢复 `Cargo.lock`、`lib.rs`、`WORK.md`/OpenSpec 勾选。
