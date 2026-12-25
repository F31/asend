# ADR-004 M0.3 文件清单与块摘要依赖准入

- 日期：2026-12-22
- 状态：已采纳（M0.3 文件清单/块摘要；ARC-11 后纯清单元数据/摘要原语位于 kernel，文件 staging/哈希文件读取位于 core，均继续使用 blake3 依赖）
- 范围：M0.3 文件传输核心（清单 ID、块摘要、最终摘要）

## 问题

P06/P08 要求 `manifest_id`、`BLOCK.digest` 与 `final_digest` 使用 BLAKE3-256。workspace 尚无 BLAKE3 实现；按指南新增依赖需 ADR 与验证。

## 候选与准入

| 依赖 | 用途 | 替代 | 许可证 | 默认特性 | 平台/体积影响 |
|---|---|---|---|---|---|
| `blake3` 1.x | manifest_id、BLOCK.digest、final_digest 的 BLAKE3-256 | 手写 BLAKE3、仅 SHA-256（不符合协议） | CC0-1.0 OR Apache-2.0 | 默认特性（`std`；不启用 rayon/multithreaded） | 纯 Rust + 少量汇编/优化路径；无外部服务；跨平台可构建 |

## 验证结果

- 依赖加入后本机构建通过；`blake3::hash(b"")`、`blake3::hash(b"abc")` 32 字节摘要用于 M0.3 测试。
- `final_digest` 按 P06 顺序：先拼接 manifest_id，再按清单顺序拼接每个普通文件的 32 字节 BLAKE3 摘要，再作 BLAKE3-256（目录不参与，空文件参与）。

## 决定

1. 采用 `blake3`（默认 `std`，不启用多线程特性），不引入其他哈希库替换协议摘要。
2. 本 ADR 仅覆盖 M0.3 核心文件清单/块/提交恢复；文件帧 20～34 的完整网络接入在后续 M0.3 卡继续按 P06～P09 落地。

## 可逆退出

移除 `files` 模块与 `m0_3_files` 测试、从 `Cargo.toml` 去掉 `blake3` 并恢复 `Cargo.lock`、还原 `WORK.md`/OpenSpec 勾选即可回到 M0.2 状态。
