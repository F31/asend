# arc03-bindings-exit-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-03 绑定仓储与可靠退出。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 失败测试（实现前）

先新增三组行为测试，引用尚不存在的 `asend_core::binding_repository::BindingRepository` 契约：

- `crates/asend-core/tests/binding_repository.rs`（3 项）：单写 DataDir 竞争、版本检查与过期修订冲突、损坏/缺字段/未知版本拒绝且不改写、只读 DataDir 拒绝写入、只读目标写入失败保留旧状态并清理临时文件、撤销后重启仍保留 tombstone、运行时旧快照不覆盖新撤销、并发撤销串行化。
- `crates/asend-cli/tests/arc03_bindings.rs`（初版 1 项）：`node --revoke` 在 ready 前持久化撤销且重启后保持。
- `crates/asend-desktop/tests/arc03_bindings.rs`（初版 3 项）：运行中撤销后退出不得覆盖较新撤销并报告失败；撤销持久化失败不返回成功；桌面与另一适配器顺序共享版本化文件。

首次运行：

- `cargo test -p asend-core --test binding_repository --locked --offline`：退出 101，`unresolved import asend_core::binding_repository`。
- `cargo test -p asend-cli --test arc03_bindings --locked --offline`：退出 101，缺新模块（同时发现测试缺少 `Read` 导入，已修正）。
- `cargo test -p asend-desktop --test arc03_bindings --locked --offline`：退出 101，缺新模块。

实现仓储后首次运行核心测试：两项通过，一项因测试夹具把包含 revoked tombstone 的 store 整体替换成新 store 而失败；修正夹具为在原快照上追加第二绑定后通过（未修改产品逻辑迎合测试）。CLI/桌面初版 4 项行为测试在适配器接入后通过；随后补充 CLI `send` 遇损坏绑定 fail closed 与桌面损坏绑定拒绝授权两项负向覆盖（测试数变为 CLI 2、桌面 4）。

## 实现变更

- 新增 `crates/asend-core/src/binding_repository.rs`
  - `BindingRepository { from_data_dir(&DataDir), from_path(&Path) }` 是 `bindings.json` 唯一文件所有者，返回 `BindingSnapshot { store, revision }`。
  - 进程内 Arc<Mutex<()>> 串行化 load/save/revoke，写入走 `PersistentJson::save_checked`（唯一临时文件、`sync_all`、原子 rename、修订比较）；过期修订返回 `RevisionConflict`，损坏或未知版本返回 `Corrupt`/`UnsupportedVersion` 且不改写。
  - `revoke(endpoint)` 在同一临界区加载最新快照、写入 tombstone 并持久化成功后才返回快照；反向只读/写失败不改变文件。
- `crates/asend-core/src/pairing.rs`
  - 删除 `BindingStore::save/load` 与 `PairingError::Storage`；`BindingStore` 仅保留内存授权/撤销模型。
- 适配器统一经仓储：
  - 桌面 `serve` 持有 `DataDir` 并从其构造 `BindingRepository`，`ServerState` 共享该仓储；配对确认、trust、revoke、运行时启动、发送/接力/文件/收件箱/目录读取统一经仓储加载/保存；`runtime_revoke` 允许运行中撤销并以 `revoke()` 持久化成功后才返回 200；保存映射复用 `persistence_failure`（权限/只读、损坏、修订冲突、IO 分类）。
  - 桌面 `run_runtime_host`：停止接单 → 排空连接 → 修订检查提交绑定 → `runtime.shutdown` → 汇总错误；旧快照提交冲突写入 `last_error` 且不覆盖新撤销；`runtime_stop` 在退出失败时返回 500 `RUNTIME_SHUTDOWN` 并更新状态。
  - 桌面 `runtime_start` 所有失败回滚与关闭超时路径不再忽略 `shutdown` 结果；Ctrl-C 退出报告运行时任务错误/超时。
  - CLI `pair/node/send/send-group/send-file/receive-file` 均从 `DataDir` 构造仓储加载/保存；`node --trust/--revoke` 在 ready 前持久化；`node` 退出顺序改为停止接单、排空、提交绑定、关闭运行时、报告失败；运行中 `send/file` 传递持久化 revoked 列表。
  - bench 主程序与 a06 测试改用仓储；既有测试夹具迁移到 `BindingRepository`。
- `crates/asend-core/tests/architecture.rs` 增加 `BindingStore` 不直接读写文件、仓储使用 `save_checked`/损坏错误检查的守卫。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 56 个 test result 全通过，合计 228 passed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：core `binding_repository` 3 项、CLI `arc03_bindings` 2 项、desktop `arc03_bindings` 4 项、architecture 守卫均通过。

## 未测项（NOT_RUN）

- Windows 实机文件锁、原子替换、只读属性与进程退出/清理复验。
- 非 root 用户真实文件系统只读权限拒绝（当前为 root；已覆盖只读 DataDir 模式、只读目标文件与损坏/版本拒绝）。
- 真实掉电/介质耐久（仅覆盖进程中原子路径与中断单测、写失败保留旧状态和临时文件清理）。
- 注入真实 `runtime.shutdown` 失败（已实现错误汇总与 API/CLI 报错路径；桌面冲突恢复场景实测，关闭失败注入 NOT_RUN）。
- CLI 退出提交绑定时与另一适配器并发修订冲突的独立集成注入（桌面运行时退出冲突已测，仓库级 stale snapshot 冲突已测）。
- 真实双机、独立实现、性能基准。

## 回退与下一步

- 回退：删除 `binding_repository.rs` 与三份新增测试，恢复 `pairing.rs` 的 `BindingStore::save/load` 与桌面/CLI/bench 调用方旧路径，并还原 `WORK.md` 本卡记录；回退会重新引入绑定撤销仅在退出保存、旧快照覆盖、忽略保存/shutdown 错误和运行中无法撤销的问题。
- 下一步：按顺序推进 ARC-04 统一操作状态机与幂等恢复。
