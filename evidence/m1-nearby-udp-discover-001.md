# CLI 附近设备 UDP 发现（文件传输最小闭环）

- 时间：2026-12-24
- 目标：在已建立信任的前提下，发送端无需手工输入接收端 IP/端口，自动发现唯一附近的文件接收端。
- 实现：
  - `receive-file` 新增 `--discover UDP_BIND_ADDR [--alias NAME]`：要求控制端口固定且数据端口=控制端口+1；启动 UDP 发现响应器，用现有 `DiscoveryPacket` 协议响应 Probe（不修改线协议），响应仅包含实例提示/别名/控制端口。
  - `send-file` 新增 `--discover UDP_TARGET_ADDR`：发送广播/单播 Probe，等待最多 2 秒收集响应；唯一匹配时使用响应源 IP + 控制端口作为控制地址、控制端口+1 作为数据地址；无响应或多响应（可能多设备）明确失败，要求显式 `--addr/--data-addr`；不与显式地址同时使用。
  - 信任校验保持原样：仍需 `--trust` 或已记住的唯一绑定；发现本身不自动信任陌生设备。
- 测试：
  - 回环测试：接收端固定连续端口并启用 UDP responder，发送端仅用 `--discover 127.0.0.1:<udp>` + 显式 trust 成功发送并保存字节；
  - 负向：无响应返回 `no nearby receiver responded`；
  - 全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI release 重建。
- 限制：未实现 LocalSend 式自动信任/一次性免配对；发现协议只广播/单播一个控制端口，数据端口约定为控制端口+1；多设备只拒绝不提供列表；真实跨机 UDP 广播/防火墙尚未验证；桌面 UI 附近设备列表仍 NOT_RUN。

## 附近列表与多候选提示

- 新增 `asend-cli discover --addr UDP_ADDR`：发送 Probe 并列出附近响应器 `nearby addr=IP:CONTROL_PORT alias=NAME instance=HEX`，无响应退出 1。
- `send-file --discover` 在多响应时列出所有候选地址并拒绝自动选择；无响应/多响应均要求用户检查或使用显式 `--addr/--data-addr`。
- 回环测试新增 `discover` 列表断言，确认显式 `--alias` 与源 IP/控制端口出现在列表中；全量测试、fmt、clippy、OpenSpec strict 126/126 通过；Windows CLI 重建。
