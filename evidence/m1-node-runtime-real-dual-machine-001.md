# m1-node-runtime 真实双机基础链路（2.4b1）

- 日期：2026-12-24
- 范围：`m1-node-runtime` 2.4b1 基础真实双机配对/发送/回执；2.4b（ND01/ND02/ND41 全套、断电/Windows 平台路径完整验收）仍 NOT_RUN
- 环境：
  - 本机：WSL2 mirrored，Linux x64，`10.0.0.184/25`
  - 对端：Windows 11 x64 Intel，`10.0.0.142/25`，LAN 可达（ping 约 12–35ms）
  - 端口：配对监听 TCP `49210`，节点监听 TCP `49211`
- 构建：本机 `rustup target add x86_64-pc-windows-gnu` + `gcc-mingw-w64-x86-64`，`cargo build --release --target x86_64-pc-windows-gnu -p asend-cli -p asend-desktop --locked` 成功；Windows PE x64 产物：`asend-cli.exe`（11M）、`asend-desktop.exe`（11M）。交叉构建仅产生 `target/` 产物，源码未改。

## 步骤与结果

1. 在笔记本上以 `asend-cli.exe pair --listen 0.0.0.0:49210` 启动监听，本机 `asend-cli pair --addr 10.0.0.142:49210` 连接；两端交换 `local_code` 并在对端提示符显式输入对方配对码。
   - 笔记本输出：`asend-pair listening addr=0.0.0.0:49210`、`asend-pair local_code=<redacted>`、`asend-pair confirmed peer=c3e82b8cd751fe7800a8a8b365158d4714a428e8e30b0f4919ba90cc383477bc bindings=1`
   - 本机输出：`asend-pair local_code=<redacted>`、`asend-pair confirmed peer=c6e8ed98df7c4f085348eb19ec75cbd3bb373148003d650bc1b261c527b0bf5f bindings=1`
   - 两端 `bindings.json` 均写入 1 条 `Pending` 绑定，`revoked=[]`。
2. 笔记本防火墙放行 TCP `49211`，启动：`asend-cli.exe node --data-dir C:\asend\data-b --domain 81818181818181818181818181818181 --peer 82828282828282828282828282828282 --listen 0.0.0.0:49211`
   - 输出：`asend-node ready ... endpoint=c6e8ed98df7c4f085348eb19ec75cbd3bb373148003d650bc1b261c527b0bf5f listen=0.0.0.0:49211 accept=on trusted=1`
3. 本机发送：
   `asend-cli send --data-dir <dirA> --addr 10.0.0.142:49211 --domain 71717171717171717171717171717171 --peer 72727272727272727272727272727272 --trust 81818181818181818181818181818181:82828282828282828282828282828282:c6e8ed98df7c4f085348eb19ec75cbd3bb373148003d650bc1b261c527b0bf5f --to-domain 81818181818181818181818181818181 --to-peer 82828282828282828282828282828282 --text "real dual-machine hello"`
   - 本机输出：`sent message=01000000002c473418f4126780481b15 result=2 endpoint=c6e8ed98df7c4f085348eb19ec75cbd3bb373148003d650bc1b261c527b0bf5f state=delivered`
   - 本机 `messages.db`：deliveries=1，state=`DELIVERED`，receipt_result=2，delivery=3，ttl_seconds=60。
   - 笔记本 node 输出：`asend-node accepted peer=c3e82b8cd751fe7800a8a8b365158d4714a428e8e30b0f4919ba90cc383477bc`、`asend-node envelope duplicate=false count=1 receipt=true`。

## 真实观测/异常

- 笔记本 node 窗口出现多次 `accept failed: handshake step timed out`：发生在笔记者监听刚启动前，本机测试连接脚本重试/主动杀掉未完成握手的连接，属于测试探测噪声，未作为产品失败计入。
- 成功收包后 node 输出：`connection failed: io error: peer closed connection without sending TLS close_notify`。说明发送端收到回执后未发送 TLS close_notify 即关闭连接；本次不影响 delivered/回执结果，但应作为后续优雅关闭/日志降噪项复查。
- 配对码/密钥/完整身份私钥未写入本证据；仅保留公开端点 ID 与状态摘要。

## 复验（2026-12-24，TLS 关闭修正后）

- 本机用新核心发送第二条消息：`sent message=01000000002c86c218f413188217bc5b result=2 ... state=delivered`；Windows 端输出 `asend-node accepted peer=c3e82b8c...`、`envelope duplicate=false count=2 receipt=true`，**未再出现** `peer closed connection without sending TLS close_notify`。
- 复验时（旧 exe）仍周期性出现 `accept failed: handshake step timed out`；已确认是空闲监听超时被当成错误，已由 2.4b1b 修复并本机验证。

## 反向发送复验（Windows → 本机）

- 本机管理员 PowerShell 放行本地 Windows 入站 TCP `49212`（`New-NetFirewallRule -DisplayName "asend reverse test 49212" -Direction Inbound -Protocol TCP -LocalPort 49212 -Action Allow`）；此前未放行时 Windows→WSL 连接会握手超时。
- 首次因配对 Pending 绑定超过 TTL（约 5 分钟）本机 node 拒绝 `peer has no valid binding`；重启本机 node 显式 `--trust 8181...:8282...:c6e8...` 激活绑定后监听 `0.0.0.0:49212`（`accept=on trusted=1`）。
- 笔记本执行 CLI `send --addr 10.0.0.184:49212 --trust 7171...:7272...:c3e8... --to-domain 7171... --to-peer 7272... --text "reverse dual-machine hello"`：
  - 笔记本输出：`sent message=0100000000001f2818f413cc4b59fa28 result=2 endpoint=c3e82b8cd751fe7800a8a8b365158d4714a428e8e30b0f4919ba90cc383477bc state=delivered`
  - 本机 node 输出：`accepted peer=c6e8ed98df7c4f085348eb19ec75cbd3bb373148003d650bc1b261c527b0bf5f`、`envelope duplicate=false count=1 receipt=true`；无 `accept failed` / TLS `close_notify` 警告。
  - 本机 `messages.db` deliveries 共 3 条，均 `DELIVERED`/result=2；新增 `0100000000001f2818f413cc4b59fa28`。

## 真实跨机群发复验

- 本机 CLI `send-group --data-dir <dirA> --domain 7171... --peer 7272... --conversation-id cccc... --member 8181...:8282...:c6e8...:10.0.0.142:49211:dddd... --text "real cross-machine group hello"`：
  - 首次输出 `sent-group delivered=1 offline=0 failed=0`；Windows node 输出 `accepted peer=c3e82b8c...`、`envelope duplicate=false count=3 receipt=true`，但关闭时出现 `peer closed connection without sending TLS close_notify`。
  - 修复：`dispatch_fixed_group_inner` 在收到回执后关闭群发业务连接（1s 超时 `shutdown()` 发送 close_notify）；全量 184 测试与 clippy 通过。
  - 复验：本机再次 `send-group` 输出 `delivered=1 offline=0 failed=0`；Windows node 输出 `accepted peer=...`、`envelope duplicate=false count=4 receipt=true`，之后无新的 `close_notify` 警告。
- 该群发为单成员（B），未做多成员并发真实跨机、离线成员/部分投递/群 revoke/epoch 变更。

## 真实双机断连/重试复验

- 本机 WSL 使用 `iptables -I OUTPUT -p tcp -d 10.0.0.142 --dport 49211 -j REJECT --reject-with tcp-reset` 临时拒绝出站 2 秒（非真实物理断网，仅本机防火墙模拟），随后删除规则。
- 本机 `asend-cli send --retries 10 --retry-delay-ms 1000 --text "real dual-machine reconnect retry"`：
  - `attempt=1/11`、`attempt=2/11`：`asend-send connect failed: io error: Connection refused (os error 111)`
  - 恢复后 `attempt=3/11` 成功：`sent message=01000000002d0a0c18f414bbff012ea9 result=2 endpoint=c6e8... state=delivered`
  - Windows node：`accepted peer=c3e82b8c...`、`envelope duplicate=false count=5 receipt=true`，无 close_notify 警告。
- 结束后确认 iptables OUTPUT 无残留 49211 规则。

## 真实双机撤权与恢复复验

- Windows node 重启时 `--trust A --revoke c3e82b8c...`；本机发送被拒绝：`asend-send connect failed: io error: received fatal alert: HandshakeFailure attempt=1/1`（exit 1）。
- 停止后改用不带 `--revoke` 的原命令重启，加载已持久化撤销记录失败：`asend-node bindings failed: endpoint certificate revoked`；说明撤销持久化，不能在原存储内直接重新信任。
- 恢复路径：Windows 使用新数据目录 `C:\asend\data-b2`（新身份 endpoint=`7ee54db2bf30e78498c4d44e5225acc7e54f11a4422b97316e20e89a8b501c69`），显式 `--trust A` 启动 node；本机以新端点发送：
  - `sent message=01000000002d306118f415202cc956c5 result=2 endpoint=7ee54db2... state=delivered`
  - Windows node：`accepted peer=c3e82b8c...`、`envelope duplicate=false count=1 receipt=true`。
- 限制：未实现同存储“解除撤销/重新配对激活”流程；恢复通过新数据目录/新身份完成；未测多端点撤销与群成员撤销真实跨机。

## 真实跨机多成员群发复验

- 拓扑：发送方 A 本机；成员 B 为 Windows 笔记本 node（`10.0.0.142:49211`, endpoint `7ee54db2...`）；成员 C 为本机第二节点（`127.0.0.1:49213`, endpoint `775b167c...`，独立数据目录 `/tmp/opencode/asend-real/c`、domain `91...`/peer `92...`、--trust A）。
- 首次发送（B 离线）：`sent-group delivered=1 offline=1 failed=0`；C 收到 `accepted/envelope count=1 receipt=true`。
- 启动 B 后重发同一 conversation `ab...` 的新文本：`sent-group delivered=2 offline=0 failed=0`。
  - C log：`accepted peer=c3e82b8c...`、`envelope duplicate=false count=2 receipt=true`。
  - Windows B log：`accepted peer=c3e82b8c...`、`envelope duplicate=false count=2 receipt=true`。
- 限制：一个成员为真实跨机 Windows，另一个成员为本机第二节点；未构造两个远程成员或更多（3..32）成员并发网络矩阵；未测部分投递重试/群 revoke/epoch 更新。

## 未测项/限制

- 已完成双向基础发送、单成员真实跨机群发、本地防火墙模拟 2 秒断连重试；未测真实物理断网/断电、双向同时发送、并发竞态、多成员群发/离线部分投递、接力/文件在真实跨机下的投递。
- 未测真实弱网、丢包、超时重试、断网恢复、断电/重启、撤权、版本竞争、长时间压测。
- 未做桌面 `serve` HTTP API 跨机控制（loopback Host 限制）与真实浏览器 UI 跨机验证；真实 Windows 平台路径（信号/句柄/路径/权限）未完整验收。
- ND01/ND02/ND41 与 m1-node-runtime 2.4b 全套真实回归仍 NOT_RUN（保留 0 通过/0 失败原始分母，不把本基础链路计入全套验收）。

## 回退

交叉工具链与 `target/x86_64-pc-windows-gnu` 产物可删除；本机测试数据位于 `/tmp/opencode/asend-real/a`，笔记本侧测试数据位于 `C:\asend\data-b`，可删除；还原 `openspec/changes/m1-node-runtime/tasks.md` 2.4b1 与 `WORK.md` 本条，删除本证据。
