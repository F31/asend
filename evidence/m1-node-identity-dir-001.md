# M0.4cc M1 node 身份目录加载/生成

- 日期：2026-12-22
- 范围：`m1-node-identity-dir`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现配对/信任绑定/密钥加密/监听地址/网络流程/Windows ACL/双机验收，相关项 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/identity.rs`：新增 `load_or_generate_in_dir(dir)`：cert.der/key.pk8 均存在则加载；均不存在则生成、保存并重新加载校验；仅存在一个返回 `IdentityError::Certificate`，不覆盖已有文件。
- `crates/asend-cli/src/main.rs`：`--data-dir DIR`（非空）解析；启动前加载/生成身份，失败 stderr `asend-node identity failed` 退出 1；ready 行追加公开 `endpoint=<64位hex>`；不打印密钥/证书。
- `crates/asend-cli/tests/node.rs`：新增重启复用测试（两次启动 endpoint 相同、cert/key 存在、key 权限 0600）与半目录失败测试（退出1、不生成 key.pk8），先红灯。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 153 通过（新增 2 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 100 passed, 0 failed |

## 未测项与已知限制

- 身份目录无配对/信任绑定加载、密钥口令加密/轮换/备份/原子替换；save_to_dir 直接写两文件，崩溃窗口可能留下半目录（下次启动报错）。
- Windows ACL/权限、持久化介质故障未测；仅 Unix 测 0600。
- 无网络监听/文件命令/双机流程；真实环境、断电、Windows/NFC/K06、独立实现、M0 复核 NOT_RUN。
- 回退：还原 `identity.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
