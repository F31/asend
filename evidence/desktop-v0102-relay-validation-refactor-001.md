# M0.4ep 接力记录校验抽象优化

- 日期：2026-12-23
- 范围：`crates/asend-desktop/src/main.rs` 接力记录/操作 JSON 校验（不改变协议、接口或持久化格式）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）

## 变更

- 新增小粒度校验助手，避免重复 `contains_key` / `as_str` / `is_some_and` / `decode_hex_exact` 链：
  - `has_exact_keys`：精确字段集合检查；
  - `enum_field`：字段必须为指定闭集字符串；
  - `string_field`、`u64_field`、`hex_field`、`hex_string_len`；
  - `optional_positive_u64`、`optional_bounded_string`。
- `validate_relay_db`：
  - 使用 `KEYS` 常量与 `has_exact_keys` 替代 14 个 `contains_key` 串联；
  - 枚举值使用 `DIRECTIONS/KINDS/STATES/CONFIRMATIONS` 常量 + `enum_field`；
  - 十六进制字段使用 `hex_field(object, key, bytes)`；
  - `expires_at_ms`/`failed_reason` 先独立校验再合并为布尔表达式，去除重复校验；
  - operations 校验改用 `has_exact_keys`/`hex_field`/`hex_string_len`/`u64_field`。
- 保持原字段数量、枚举闭集、十六进制长度、可选限期/失败原因和错误响应语义不变。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `cargo test -p asend-desktop --locked` | 0 | 8 通过（覆盖 relay 读写/过期/失败/回环） |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

（此前完整工作区为 183 测试；本次仅局部重构，已运行 desktop 集成测试。）

## 未做/风险

- 仅抽象了接力校验路径；其他偏好/公告/收件箱/成员/助手等校验仍保留原有写法，后续可复用这些助手继续迁移。
- 未引入新依赖、未改变行为；真实浏览器/双机/平台验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/src/main.rs`；还原 `WORK.md`；删除本证据。
