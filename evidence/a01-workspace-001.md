# A01 最小工程与测试入口

- 日期：2026-12-22
- 范围：A01（最小 Cargo workspace、契约向量加载测试、干净构建与复核命令）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库，无法执行 `git diff --check`）
- 工具链：rustc 1.96.0、cargo 1.96.0；锁文件 `Cargo.lock`

## 变更文件

- 新增 `Cargo.toml`、`Cargo.lock`
- 新增 `crates/asend-core/Cargo.toml`、`crates/asend-core/src/lib.rs`、`crates/asend-core/tests/contract_vectors.rs`
- 新增 `crates/asend-cli/Cargo.toml`、`crates/asend-cli/src/main.rs`
- 新增 `crates/asend-bench/Cargo.toml`、`crates/asend-bench/src/main.rs`
- 新增 `docs/adr/ADR-001-a01-workspace-dependencies.md`
- 更新 `WORK.md` 与 `openspec/changes/m0-1-proof-loop/tasks.md`

## 依赖准入

- 仅 `asend-core` 的 dev-dependencies 引入 `serde`（关闭默认特性，启用 `derive`）与 `serde_json`（默认特性），用于测试读取 `wire.json`；产品代码无运行期依赖。
- `cargo tree -p asend-core -e features` 输出仅列 `[dev-dependencies]`；许可证 MIT OR Apache-2.0，平台/体积影响见 ADR-001。
- tokio、rustls、prost、rusqlite、证书库未在本卡引入，待各自试验后立 ADR。

## 测试

`crates/asend-core/tests/contract_vectors.rs` 从 `reference/v0.10.1/contracts/test-vectors/wire.json` 只读加载向量，断言 12 个唯一 ID、4 条 `accept=true`、8 条 `accept=false`、hex 非空。仅证明样本加载，不期待生产解码/配对/存储/网络功能。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test --workspace`（首次，生成 `Cargo.lock`） | 0 | 1 个测试通过（contract_vectors） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 1 个测试通过，其余 0 tests（脚手架） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `cargo tree -p asend-core -e features` | 0 | 运行期无依赖；仅 dev-dependencies 列出 serde/serde_json |
| `git diff --check` | 不适用 | 目录非 Git 仓库 |

## 未测项与边界

- 未执行：严格 Python 复验、Windows 构建、A02 编解码、配对、TLS、SQLite、双进程/双机。
- `asend-cli`、`asend-bench` 仅为可构建脚手架，无产品行为；测试未断言生产功能成功。
- `reference/` 未改动。

## 回退与下一步

- 回退：删除 `crates/`、`Cargo.toml`、`Cargo.lock`、ADR-001 并撤销 `WORK.md`/OpenSpec 勾选。
- 下一步：A02 严格编解码，先写失败行为测试，记录失败原因。
