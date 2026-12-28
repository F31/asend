# HOST-35 真实双机弱网/丢包/延迟与超时边界、弱网中断续传验收

2026-12-27，任务 **HOST-35**（按优先级验证真实双机 LAN 弱网条件：本地 Linux `eth5` 使用 `tc netem` 仅对当前主机到 `192.168.124.18` 的出向流量注入丢包/延迟/抖动，验证超时诚实失败、弱网正常传输和弱网中断续传）。工作区含 HOST-19～HOST-34 未提交改动，Windows 包为 HOST-33 构建（`asend-cli.exe` `317e377c...870a56d`）；未提交、未推送。

## 1. 环境与清理

- 当前主机 WSL/Linux `192.168.124.5`（接口 `eth5`）↔ Windows 笔记本 `192.168.124.18`，端口 `40410/40411`。
- 注入命令示例：`tc qdisc replace dev eth5 root netem <参数>`；每轮结束执行 `tc qdisc del dev eth5 root` 并核对恢复为 `qdisc mq`。
- 说明：netem 在 Linux 出向路径生效（当前主机 → 笔记本方向的延迟/抖动/丢包/中断），不是双向链路损伤，也不是 Windows 侧整形；均属真实 LAN 连接。

## 2. 弱网超时边界与弱网正常传输（同一 120 秒接收窗口）

接收端一次启动等待期间依次执行：
- **100% 丢包**（`netem loss 100%`）：`send-file`（transfer_id `5411...`）退出 **1**，用时 11s，输出 `asend-send-file failed: handshake step timed out`（`evidence/HOST-35/weak-loss100.log`）→ 握手 10 秒超时边界诚实失败，连接未进入 Offer 流程。
- **12s 延迟**（`netem delay 12000ms`）：`send-file`（transfer_id `5412...`）退出 **1**，用时 3s，输出 `asend-send-file failed: io error: No route to host (os error 113)`（`evidence/HOST-35/weak-delay12s.log`）→ 延迟导致出向 ARP/邻居解析受阻，内核返回路由不可达；**不**把它冒充为握手超时（握手超时已由上一项覆盖）。
- **30ms ±10ms 抖动延迟 + 0.5% 丢包**（`netem delay 30ms 10ms loss 0.5%`）：`send-file`（`target/accept-31/weak-net-a.bin`，2 MiB，原始 SHA-256 `74310f28f38f80483871a8441ce2c0128f5f0c691334677887a5f1e1b25cbcc1`，transfer_id `5353...`）退出 **0**，用时 5s（`evidence/HOST-35/weak-delay30ms-loss0.5.log`）：
  `asend-send-file saved transfer_id=53535353535353535353535353535353 manifest_id=00d3cf2e7d23593fbd1c6ad3e3f586b060a3c6595ec336af01bd4f5ef160064c final_digest=c9f390418b9bdf9636be0fcc1f13622d1d0570859a12a47437f50364b5383cfc route_epoch=1`
- 笔记本接收端输出（用户粘贴，`evidence/HOST-35/weak-net-a-recv-b.log`）：
  `asend-receive-file saved transfer_id=53535353535353535353535353535353 manifest_id=00d3cf2e7d23593fbd1c6ad3e3f586b060a3c6595ec336af01bd4f5ef160064c final_digest=c9f390418b9bdf9636be0fcc1f13622d1d0570859a12a47437f50364b5383cfc route_epoch=1 output_dir=C:\asend-acceptance\node-b\files\output`
- 笔记本 `certutil -hashfile ...\weak-net-a.bin SHA256` 输出 `74310f28f38f80483871a8441ce2c0128f5f0c691334677887a5f1e1b25cbcc1`，与发送端原始一致（`evidence/HOST-35/certutil-weak-net-a.log`）。
- 接收端在同一等待窗口内先拒绝两次超时探测、随后正常接受弱网发送并保存，验证 accept 等待循环不因握手超时/路由失败提前退出。

## 3. 弱网中断续传（16 MiB）

- 弱网参数：`netem delay 30ms 10ms loss 0.5%`。
- 源文件：`target/accept-31/weak-resume-a.bin`，16 MiB，原始 SHA-256 `47710da028828261a1c74a5291da1e9cc69ffafc6ea147d1bad2f233745345d1`；固定 `transfer_id=52525252525252525252525252525252`。
- 首次发送约 1.5 秒被 `SIGKILL` 强制中断，退出码 **137**（`evidence/HOST-35/weak-resume-first-interrupted.log`）。
- 笔记本接收端输出 `asend-receive-file failed: file io error: io error: peer closed connection without sending TLS close_notify: ...unexpected-eof`（用户粘贴，`evidence/HOST-35/weak-resume-recv-interrupted-b.log`），保留可续传 PAUSED 状态。
- 重启 `receive-file` 后，当前主机在相同弱网参数下执行：
  `asend-cli resume-file-send ... --transfer-id 52525252525252525252525252525252 --last-epoch 1 --file target/accept-31/weak-resume-a.bin`
  退出 **0**，用时 14s（`evidence/HOST-35/weak-resume-send-a.log`）：
  `asend-resume-file-send saved transfer_id=52525252525252525252525252525252 manifest_id=43fe27858d0b296dcc2160e80aa0e59c717f18dfae7c91366f6ef5375556ac62 final_digest=571e5a1e8c8e7b04d8c3b6c04b786efeffde1897e8588d7af9d3abff154ba32d route_epoch=2`
- 笔记本落盘校验：`certutil -hashfile C:\asend-acceptance\node-b\files\output\weak-resume-a.bin SHA256` 输出 `47710da028828261a1c74a5291da1e9cc69ffafc6ea147d1bad2f233745345d1`，与发送端原始文件一致（`evidence/HOST-35/certutil-weak-resume-a.log`）；`certutil` 成功读取该输出文件证明续传落盘完成。接收端 `asend-receive-file saved ... route_epoch=2` 完整文本用户未单独粘贴，仅以落盘哈希复核为准，不伪造该行。
- netem 已在续传后清除并核对 `eth5` 恢复 `qdisc mq`。

## 4. 本地验证与证据

- 产品代码本卡未改动；HOST-33 全量 `ci-check.sh` 退出 0（112 test result，394 passed/0 failed，openspec 127 passed，`evidence/HOST-33/ci-check-after-fix.log`）。
- 日志：`evidence/HOST-35/weak-loss100.log`、`weak-delay12s.log`、`weak-delay30ms-loss0.5.log`、`weak-net-a-recv-b.log`、`certutil-weak-net-a.log`、`weak-resume-first-interrupted.log`、`weak-resume-recv-interrupted-b.log`、`weak-resume-send-a.log`、`certutil-weak-resume-a.log`。

## 5. 边界与 NOT_RUN

- 仅覆盖 Linux 出向单侧 netem 的丢包/延迟/抖动；未覆盖双向/入向整形、乱序/重复/带宽限速、Windows 侧弱网、Wi-Fi 切换。
- 未触发 120 秒 `receive wait timed out`、60 秒 progress/ready/check 超时、300 秒 confirm 超时、真实断电/介质/容量/跨实现场景；12s 延迟下内核报 `No route to host`，未观察到握手 10s 超时路径（已由 100% 丢包验证）。
- 已完成弱网续传落盘原始 SHA-256 复核；HOSTING ND06～47 全量验收仍不属于本卡。

## 6. 回退方式

- 本卡仅产生证据与临时 netem（已清除）；删除 `evidence/HOST-35.md`、`evidence/HOST-35/`、`WORK.md` 行以及 `target/accept-31/weak-*.bin` 测试文件即可；不改产品代码/schema/协议。
