# M0.4bd 清单处理 2 MiB 全局预算接入

- 日期：2026-12-22
- 范围：with_load 接收端按 MANIFEST 页预留 LoadControl 2 MiB 全局 manifest 处理预算
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现 64 MiB 流式清单索引；默认入口仍不挂 LoadControl；暂停恢复重新入轮、CREDIT/字节窗口、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：MANIFEST 页解析时用 `message_frame_len` 计算页长，若 with_load 提供 LoadControl，则 `reserve_manifest` 获取 guard 存入 Vec；超额发 `REJECT(MANIFEST_BUDGET)` 并返回 `FileError::Load(ManifestBudgetExceeded)`；create_offer/accept 后释放 guard。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `receive_manifest_respects_global_budget_and_rejects`（先红灯）；成功接收测试增加 manifest_bytes 归零断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 114 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 67 passed, 0 failed |

## 未测项与已知限制

- 预算按接收每页编码帧长度计；成功时在 create_offer/accept 后释放，本地仍继续持有解析后的 manifest 结构，未将其内存计入后续传输阶段。
- 仍未支持 64 MiB 流式清单索引；默认接收入口仍传 None，不自动挂 LoadControl。
- 未实现 2 MiB 预算下的并发多接收端压力测试；仅单接收 + 预设占满测试。
- 未实现接收 CREDIT/字节窗口、暂停恢复重新入轮。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
