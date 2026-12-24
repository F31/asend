# M0.4cb M1 无头 node CLI 运行参数配置

- 日期：2026-12-22
- 范围：`m1-node-runtime-config`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现配置文件/身份/监听地址/网络监听/扩展启用/公网上传开关/双机验收；真实环境与 Windows 验收仍 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：`node` 支持 `--concurrency N`（1..=100000）、`--sample-ms N`（>0）、`--shutdown-ms N`（>0）手写解析；缺失值/未知参数/非法/零值输出错误与 usage 到 stderr 退出 2；ready 行回显 `concurrency/sample_ms/shutdown_ms` 与 `extensions/public/uploads=false`；扩展/公网/上传不可由 CLI 开启。
- `crates/asend-cli/tests/node.rs`：新增合法 flags 启动/SIGTERM 退出 143 测试与零值/未知 flags 退出 2 测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 151 通过（新增 2 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 99 passed, 0 failed |

## 未测项与已知限制

- 未支持配置文件、身份/密钥加载、监听地址、发现/mDNS 启动、扩展/公网/上传开关；节点仍只有生命周期骨架。
- 参数解析为手写；未覆盖重复 flag 语义/负数边界（解析失败退出2）。
- 未实现网络流程、双机互传、r2 回归或桌面原型；真实环境验收 NOT_RUN。
- Windows 实机与真实断电/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
