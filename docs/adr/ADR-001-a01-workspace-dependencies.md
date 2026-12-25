# ADR-001 A01 工程入口与依赖准入

- 日期：2026-12-22
- 状态：已采纳（仅覆盖 A01 最小工程与向量加载测试；ARC-11 更新协议测试路径，ARC-12 起 core 依赖可按 feature 裁剪）
- 范围：M0.1 / A01；不冻结 M0.1 后续卡的网络、编码与存储依赖

## 问题

A01 需要最小可构建 Cargo workspace，并在测试中加载只读契约 `reference/v0.10.1/contracts/test-vectors/wire.json`，校验 12 个唯一 ID、4 条正例与 8 条负例。仓库此前无 Cargo 工程；`asend-core` 必须保持无界面、无外部服务依赖，新增依赖需先说明用途、替代、许可证、默认特性、平台与体积影响。

## 候选

| 依赖 | 用途 | 替代 | 许可证 | 默认特性 | 平台/体积影响 |
|---|---|---|---|---|---|
| `serde`（derive） | 测试反序列化 `wire.json` | 手写 JSON 解析 | MIT OR Apache-2.0 | 关闭默认特性，仅启用 `derive` | 构建期生成代码；仅测试依赖，不进入产品二进制 |
| `serde_json` | 测试读取 JSON 向量 | 无成熟小型替代 | MIT OR Apache-2.0 | 默认特性（`std`） | 仅测试依赖，不进入产品二进制 |

M0.1 后续候选（本 ADR 不引入，待各自试验后再立 ADR）：`tokio`、`rustls`/`tokio-rustls`、`prost`、`rusqlite`、Ed25519/X.509 证书生成与解析库。A01 不引入运行期依赖，避免在未验证前扩大构建面与体积。

## 验证结果

- 测试只做样本加载与计数断言，不期待尚不存在的生产解码、配对、存储或网络功能。
- 测试仅以 dev-dependencies 引入 `serde`/`serde_json`，`cargo tree -p asend-core -e features` 确认产品库本身无运行期依赖。
- 构建与测试命令见 `WORK.md` A01 记录与 `evidence/a01-workspace-001.md`。

## 决定

1. 建立 Cargo workspace：`asend-core`（库）、`asend-cli`（仅 demo 入口）、`asend-bench`（后续双进程/故障/测量入口）。`asend-desktop` 暂不建 crate，只保留边界，GUI/WebView 不进入 M0.1。
2. `asend-core` 仅新增测试依赖 `serde`（关闭默认特性、启用 `derive`）与 `serde_json`；产品代码无依赖。
3. 测试最初位于 `crates/asend-core/tests/contract_vectors.rs`，从仓库根只读加载契约向量，不复制/改写 `reference/`；ARC-11 后已迁至 `crates/asend-protocol/tests/contract_vectors.rs`，原 core `protocol` 模块移入 `asend-protocol`（compat re-export 已删除）。
4. 锁文件 `Cargo.lock` 入库，后续复核命令加 `--locked`。

## 可逆退出

删除 `crates/`、根 `Cargo.toml`、`Cargo.lock` 与本 ADR 即可回到 A00 状态；`reference/` 与 `docs/asend_V0.10.1` 无改动。后续若改用手写解析或测试夹具，可用相同测试断言替换这两个 dev-dependencies。
