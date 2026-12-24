# M0.4bw mDNS 网卡授权边界、5353 组播接口与已知答案查询编码

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b2a
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未接入系统 mDNS 库或 OS 网卡权限 API；未实现守护响应中的已知答案抑制执行与真实 5353 组播测试（2.4b2b2b2b2b NOT_RUN）；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns.rs`：`MdnsError` 增 `UnauthorizedInterface` 与显示文本。
- `crates/asend-core/src/mdns_udp.rs`：新增 `MDNS_PORT=5353`、`MDNS_MULTICAST_V4=224.0.0.251`、`InterfacePermission{Granted,Denied}`；`new_authorized` 在 Denied 返回 UnauthorizedInterface，`new` 保持 Granted 兼容；`join_multicast_v4`/`join_multicast_v6` 委托 std UdpSocket；新增 `encode_mdns_query_with_known_answers` 编码 PTR 已知答案（QDCOUNT/ANCOUNT/TTL/实例名），`encode_mdns_query` 复用空已知答案路径。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增测试：Denied 构造拒绝；5353/224.0.0.251 常量；已知答案查询 QDCOUNT=1/ANCOUNT=1 且问题名可解析（先红灯缺接口/常量/函数）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 145 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 94 passed, 0 failed |

## 未测项与已知限制

- 权限仅由调用方传入 InterfacePermission；未调用 OS 网卡授权/移动本地网络权限 API，未探测接口真实权限。
- 组播加入方法未做环回/5353 实机测试，也未自动选择接口地址或加入 mDNS 守护循环。
- 已知答案仅编码，未在响应端执行 TTL>半剩余抑制/重复应答抑制；调用方需自行筛选。
- 系统 Bonjour/mDNS 库适配、查询抑制、持续守护响应未实现。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `mdns.rs`、`mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
