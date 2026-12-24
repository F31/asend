# M0.4h 固定群调度接口与 ConnectionIo 泛化

- 日期：2026-12-22
- 范围：M0.4h（固定群逐端分发的调度器版本、缺失端点键前置校验、`TransferIo` 重命名为通用 `ConnectionIo`）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**调用方默认切换、自动端点键配置、并发群分发、多任务公平、双工循环、后台定时采样、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- 重命名 `crates/asend-core/src/transfer_io.rs` → `connection_io.rs`，`TransferIo` → `ConnectionIo`；更新 `lib.rs` 与 `transfer/*` 引用，作为业务/数据连接直发/调度统一适配。
- `crates/asend-core/src/group.rs`：
  - 新增 `GroupError::MissingEndpointKey`。
  - 新增 `dispatch_fixed_group_scheduled`：显式接收 `&mut TrafficScheduler` 与 `&HashMap<Subject, [u8;16]>` 端点键；在 `prepare_group_outbound` 前校验全部目标存在键，避免部分写入。
  - 内部 `dispatch_fixed_group_inner` 复用直发/调度两条路径；每成员经 `ConnectionIo` 发送 Envelope 并接收回执；原 `dispatch_fixed_group` 保持直发包装。
- 修改 `crates/asend-core/tests/m0_2_discovery_group.rs`：群分发测试改走 scheduled 路径并断言调度额度归零/峰值；新增缺失端点键无部分写入测试。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先改测试调用 `dispatch_fixed_group_scheduled` 并运行，退出 101（函数不存在），确认红灯；实现后首轮编译发现 `exchange_envelope` 错误类型混用，内联为 `GroupError` 前置校验 + `FileError` 传输结果后通过；未放宽产品逻辑。新增缺失键测试一次通过。

## 覆盖内容

- 调度群分发：两个在线成员 + 一个离线成员经 `dispatch_fixed_group_scheduled` 分发；在线成员各持久化 1 条并回执 DELIVERED，离线成员列入 `offline` 且保持 QUEUED；发送侧调度队列/在途/control/app/tx 额度归零，应用峰值 ≥1。
- 缺失端点键：空映射时返回 `MissingEndpointKey`，消息/投递计数均为 0，调度队列/在途为 0（前置校验先于 `prepare_group_outbound`）。
- 回归：原群组验证/配额/接收/发现测试与其余工作区测试全部通过；直接分发接口保留。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 66 通过（m0_2 6 个、m0_4 系列等） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 20 passed, 0 failed |

## 未测项与已知限制

- 群组调度仍逐成员串行连接/发送；未做并发分发、重试状态机、失败后继续/取消组合测试；运行中撤权导致 ConnectionIo 泵后返回错误按 failed 处理并 mark_unknown，未专项测试。
- 端点键由调用方显式映射，未提供上层配置/持久化生成策略；默认调用方仍使用直发 `dispatch_fixed_group`。
- 调度器全局视图与队列 DRR 跨端点公平性、每端点独立额度队列、双工读写循环、后台定时采样未实现。
- 正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06、独立实现互通与 M0 复核 NOT_RUN。
- 回退：还原 group/connection_io/transfer 引用/测试与 OpenSpec/WORK 勾选，删除本证据。
