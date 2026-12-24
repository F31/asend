# M0.4bv UDP DNS-SD 公告/查询后端

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b1，mDNS UDP 后端与 DNS 记录编解码
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；仅环回 UDP 测试
- 边界：**未做系统 mDNS 库适配、224.0.0.251:5353 组播加入、网卡授权探测、已知答案抑制/完整缓存刷新（2.4b2b2b2b2 NOT_RUN）；未与系统同时注册冲突检测；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns_udp.rs`：新增无压缩 DNS 编码与名称指针解码；PTR/SRV/TXT/A/AAAA 查询/广告编码；`UdpMdnsBackend` 实现 `MdnsBackend`：register 校验接口/TXT/重复并发送公告（PTR+SRV+TXT+地址），unregister 发送 TTL0 goodbye 后移除（重复卸载 BadRecord），browse 查询 T/Q 服务并读超时收集候选（Q 缺失/重复 q 键丢弃、TTL0 跳过、TTL 取记录最小）；提供 `encode_mdns_query`/`encode_mdns_advertisement`/`decode_mdns_query_names`。
- `crates/asend-core/src/mdns.rs`：`validate_candidate` 改为 `pub(crate)` 供后端校验候选。
- `crates/asend-core/src/lib.rs`：导出 `pub mod mdns_udp`。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增环回 UDP 测试：Q 广告注册→浏览得到地址/端口/标签/TXT/类型候选；Q 缺 TXT 拒绝、T 空 TXT 可注册（先红灯缺模块）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 144 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 93 passed, 0 failed |

## 未测项与已知限制

- 使用调用方提供的 UDP socket 和 peer（测试为环回单播）；未加入 mDNS 组播组/未做系统 Bonjour 库适配/未探测未授权网卡。
- 编码不压缩；SRV/PTR 跨 rdata 压缩指针未支持；只实现查询/公告/browse，不含持续守护响应/查询抑制/已知答案与多接口事件。
- 多地址族时广告只发一个 A 或 AAAA；缓存刷新/撤销的完整语义未实现。
- 未与系统 mDNS 同时注册检测；调用方须保证仅用获准接口且不同时注册同实例。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：删除 `mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`、本变更/证据，还原 `mdns.rs`、`lib.rs`、`WORK.md` 与 backlog 勾选。
