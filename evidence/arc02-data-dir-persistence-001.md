# arc02-data-dir-persistence-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-02 数据目录单写所有权与统一持久化组件。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 失败测试（实现前）

先新增 `crates/asend-core/tests/data_dir_persistence.rs`（6 个行为测试，覆盖双写者竞争、只读模式、版本与修订、损坏/未知版本拒绝覆盖、临时文件并发、绑定持久化），未实现 `data_dir`/`persist` 模块时运行：

- 命令：`cargo test -p asend-core --test data_dir_persistence --locked --offline -- --test-threads=1`
- 退出码：101
- 结果：编译失败，`unresolved import asend_core::data_dir` / `asend_core::persist`（新契约尚不存在）。
- 实现首版后首次行为失败：`DataDir::open_writable` 对普通文件路径返回 `Io` 而非 `NotDirectory`，修正存在性/目录检查后通过。
- 另在 `persist.rs` 增加内部单测 `interrupted_write_keeps_previous_state_and_removes_temp_file`，通过注入 rename 前失败验证旧状态保留与临时文件清理。

## 实现变更

- 新增 `crates/asend-core/src/data_dir.rs`
  - `DataDir::open_writable`：创建/登记数据目录，打开 `.asend-data.lock` 并用标准库 `File::try_lock` 获取进程级独占锁；第二写者返回 `DataDirError::Locked`。
  - `DataDir::open_read_only`：仅校验目录存在且为目录，不创建锁文件，`is_writable=false`；`DataDir::json` 创建受读写模式约束的 `PersistentJson`。
  - 模块文档明确存储域唯一写者与格式版本来源。
- 新增 `crates/asend-core/src/persist.rs`
  - `PersistentJson` 统一 JSON 状态文件读写，文件对象携带 `format_version` 与 `storage_revision` 元数据，读取后剥离元数据再交给现有校验器。
  - 写入使用同目录唯一临时文件（PID+原子计数）、`sync_all`、原子 rename；失败清理临时文件。
  - 拒绝只读目标文件、损坏文件、缺失/未知格式版本；支持 `save` 递增修订与 `save_checked` 期望修订冲突检测；错误向上层传播。
  - `atomic_write` 供身份证书/密钥文件使用（密钥在 Unix 保持 0600）。
- 接入数据目录所有权：
  - 桌面 `serve` 启动取得可写 `DataDir` 并持至进程结束；桌面只读快照、CLI `console`/`group-show` 使用只读 `DataDir`。
  - CLI `node`/`pair`/`send`/`send-group`/`send-file`/`receive-file` 以及 group save/revoke 使用可写 `DataDir`；锁失败输出明确错误并以 1 退出。
  - mobile 实例显式持有只读 `DataDir`。
- 迁移状态文件到统一组件：
  - 桌面偏好、公告、成员、助手、发送操作、群组操作、接力、接力设置、收件箱、文件操作、联系人全部改用 `PersistentJson`，删除各自手写临时文件/`sync_all`/rename/只读检查代码；为每个存储域定义 `*_FORMAT_VERSION`。
  - `BindingStore::save/load` 改用 `PersistentJson::from_path` 与 `BINDINGS_FORMAT_VERSION=1`。
  - `identity::save_to_dir` 改用 `atomic_write`。
- 测试与夹具：
  - 新增 `crates/asend-desktop/tests/arc02_data_dir.rs`、`crates/asend-cli/tests/arc02_data_dir.rs` 验证跨进程单写拒绝与只读 console 可读。
  - 桌面测试中直接写入的 `desktop-assistant.json`/`desktop-inbox.json` 夹具补充版本元数据。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo test --workspace --locked --offline` | 0 | 53 个 test result 全通过，合计 218 passed |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：`data_dir_persistence` 6 项通过；CLI/desktop `arc02_data_dir` 各 1 项通过。

## 未测项（NOT_RUN）

- Windows 实机文件锁、原子替换/目录清理行为（Linux 通过，跨平台 API 使用标准库）。
- 非 root 用户下只读目录权限拒绝（当前环境 root；已覆盖只读目标文件、只读 `DataDir` 模式与损坏/版本拒绝）。
- 真实掉电/介质耐久（仅测试注入中断与保持旧状态逻辑，不宣称掉电耐久）。
- 事务/操作跨存储一致性与网络等待外锁（属 ARC-04/05）；真实双机、独立实现、性能基准。

## 回退与下一步

- 回退：删除 `data_dir.rs`、`persist.rs`、两份新测试与 `data_dir_persistence.rs`，恢复 `pairing.rs`/`identity.rs`/desktop/CLI/mobile 的旧持久化与直接文件写逻辑，并还原 `WORK.md` 本卡记录；回退会重新引入无锁多写、非原子绑定写入和重复临时路径。
- 下一步：ARC-03 绑定仓储与可靠退出。当前仅完成 ARC-02，未推进 ARC-03+。
