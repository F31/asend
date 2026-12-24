# engineering-baseline Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: A00 本机复验与盘点
执行 A00 时系统 MUST 在隔离虚拟环境中对 `reference/v0.10.1` 执行 `--doctor`、普通模式与 `--strict` 三个验证入口，并把报告写到包外不存在的新文件；MUST 记录 Python、依赖、libprotoc 版本与现有代码/工具链状态；MUST NOT 改写 `reference/` 下契约、样例、校验器、摘要或基线台账。静态 PASS MUST 与产品实机结果分账。

#### Scenario: 普通模式生成包外证据
- **WHEN** 开发者在隔离环境中执行 `python -B reference/v0.10.1/verify.py --report evidence/normal-001.json`
- **THEN** 报告写入新路径，命令退出码与 JSON `status`、`checks`、`warnings`、`blockers` 被记录，`reference/` 文件摘要保持不变

#### Scenario: 严格环境不符
- **WHEN** 本机 CPython 或依赖不满足 `toolchain.json` 严格版本
- **THEN** 严格复验标记 BLOCKED/NOT_RUN 并说明差异，不记作协议失败，也不放宽原校验器

### Requirement: A01 最小工程与测试入口
工程 MUST 提供可干净构建的最小 Cargo workspace，至少包含 `asend-core`、`asend-cli`、`asend-bench`，核心与 CLI MUST NOT 依赖桌面 GUI、WebView、外部服务或网络。测试 MUST 从 `reference/v0.10.1/contracts/test-vectors/wire.json` 加载契约向量并校验 12 个 ID 唯一、4 条正例与 8 条负例可解析。

#### Scenario: 干净构建与测试发现
- **WHEN** 在干净检出中运行 `cargo test --workspace --locked`
- **THEN** workspace 编译通过，A01 向量加载测试被发现并执行，且未断言尚不存在的生产功能已实现

#### Scenario: 向量索引完整性
- **WHEN** 测试加载 `wire.json`
- **THEN** 解析结果含 12 条唯一 ID，其中 4 条 `accept=true`、8 条 `accept=false`

