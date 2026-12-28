# HOST-34 真实双机 UDP 发现、发现式文件传输与群组消息验收

2026-12-27，任务 **HOST-34**（按优先级验证真实双机 LAN：UDP 发现 → `send-file --discover` → `send-group` 群组消息）。基于 HOST-33 构建（Windows 包 `asend-cli.exe` SHA-256 `317e377c2975d8f03f9c91f58bd8fe50871b891e4090faa717bdfeb9d870a56d`；工作区含 HOST-19～HOST-33 未提交改动）；未提交、未推送。

## 1. 环境与前置

- 当前主机 WSL/Linux `192.168.124.5` ↔ Windows 笔记本 `192.168.124.18`，同一局域网。
- 固定测试身份：当前主机 domain `1111...`/peer `1212...`/endpoint `ccafb480...913edf`；笔记本 node-b domain `2222...`/peer `2323...`/endpoint `49801f90...e18334`。
- 笔记本已更新 HOST-33 包并核对哈希；管理员 cmd 增加 UDP 40420 入站规则（仅 `192.168.124.0/24`）：
  `netsh advfirewall firewall add rule name="asend accept udp 40420" dir=in action=allow protocol=UDP localport=40420 remoteip=192.168.124.0/24`。
- 测试文件 `target/accept-31/discovery-file-a.bin`（44 字节，内容 `real dual-machine discovery file 2026-12-27\n`），原始 SHA-256 `70de265ded60f03d387d96f2e995efa993c856e6998ac5a26e386f666a6f3ada`；固定 `conversation-id=61616161616161616161616161616161`。

## 2. 真实双机 UDP 发现与发现式文件传输

- 笔记本启动：
  `asend-cli.exe receive-file --data-dir C:\asend-acceptance\node-b --control-listen 192.168.124.18:40410 --data-listen 192.168.124.18:40411 --discover 192.168.124.18:40420 --alias asend-win-b --domain 2222... --peer 2323... --trust 1111...:1212...:ccafb480...`
  输出 `asend-receive-file ready control_addr=192.168.124.18:40410 data_addr=192.168.124.18:40411`。
- 当前主机发现：
  `asend-cli discover --addr 192.168.124.18:40420`
  退出 **0**，输出 `nearby addr=192.168.124.18:40410 alias=asend-win-b instance=0700000000004bc018f5061dc3299bc8`（`evidence/HOST-34/dual-machine-discover-a.log`）。
- 当前主机通过发现地址发送（不再传显式 `--addr/--data-addr`）：
  `asend-cli send-file --data-dir target/accept-31/peer-a --discover 192.168.124.18:40420 --domain 1111... --peer 1212... --trust 2222...:2323...:49801f90... --file target/accept-31/discovery-file-a.bin`
  退出 **0**（`evidence/HOST-34/dual-machine-send-file-discover-a.log`）：
  `asend-send-file saved transfer_id=9290870eafda0c061e5b94c6c2b397d3 manifest_id=230ea39a09bc65d24bab0930f1d6c39df46f7b688ddca9c68a3bfda1a0730895 final_digest=82d2c5fc9fd1b58278dba39eb84189f81ccd8c9a1716b05979f88cf6a0f7baae route_epoch=1`
- 笔记本接收端输出（用户粘贴，`evidence/HOST-34/dual-machine-recv-file-discover-b.log`）：
  `asend-receive-file saved transfer_id=9290870eafda0c061e5b94c6c2b397d3 manifest_id=230ea39a09bc65d24bab0930f1d6c39df46f7b688ddca9c68a3bfda1a0730895 final_digest=82d2c5fc9fd1b58278dba39eb84189f81ccd8c9a1716b05979f88cf6a0f7baae route_epoch=1 output_dir=C:\asend-acceptance\node-b\files\output`
  双方 transfer_id/manifest_id/final_digest/route_epoch 完全一致。
- 笔记本 `certutil -hashfile C:\asend-acceptance\node-b\files\output\discovery-file-a.bin SHA256` 输出 `70de265ded60f03d387d96f2e995efa993c856e6998ac5a26e386f666a6f3ada`，与发送端原始文件一致（`evidence/HOST-34/certutil-discovery-file-a.log`）。

## 3. 真实双机 `send-group` 群组消息

- 笔记本退出接收端后启动节点：
  `asend-cli.exe node --data-dir C:\asend-acceptance\node-b --listen 192.168.124.18:40400 --domain 2222... --peer 2323... --trust 1111...:1212...:ccafb480...`，ready `listen=192.168.124.18:40400 accept=on trusted=1`。
- 当前主机发送：
  `asend-cli send-group --data-dir target/accept-31/peer-a --domain 1111... --peer 1212... --conversation-id 6161... --member 2222...:2323...:49801f90...:192.168.124.18:40400:abababababababababababababababab --text "real dual-machine group message 2026-12-27"`
  退出 **0**，输出 `sent-group delivered=1 offline=0 failed=0`（`evidence/HOST-34/dual-machine-send-group-a.log`）。
- 笔记本节点窗口输出（用户粘贴，`evidence/HOST-34/dual-machine-recv-group-b.log`）：
  `asend-node accepted peer=ccafb480fd00c1fc6ef8623fe944371539bcc13391786c8963ffcbf974913edf`
  `asend-node envelope duplicate=false count=2 receipt=true`
- 结论：真实双机群组成员定向投递成功，接收端确认发送者身份、持久化 envelope 并返回 durable receipt；`delivered=1` 与 `receipt=true` 一致。`count=2` 为该数据目录当前累计已持久化 envelope 数（此前消息仍在），未清理历史数据。

## 4. 本地验证

- HOST-33 修复后定向与回归测试见 `evidence/HOST-33.md`；`fmt`/`clippy` 通过。
- 全量 `ci-check.sh` 运行与结果见 `evidence/HOST-33/ci-check-after-fix.log`。

## 5. 边界与 NOT_RUN

- 本轮验证 UDP 单播探测（目标 `192.168.124.18:40420`）、发现式单文件传输、单成员群组投递；非广播/mDNS、多接收端选择、多成员群组/离线队列、断电/容量、HOSTING ND06～47（弱网由 HOST-35 另行验证）。
- 未改产品源码/schema/协议；HOST-34 为部署与真实网络验证记录，不替代 HOSTING 2.2/2.3/2.4/3.1 勾选。

## 6. 回退方式

- 删除 `evidence/HOST-34.md`、`evidence/HOST-34/`、`WORK.md` 对应记录，移除笔记本 UDP 40420 防火墙规则与新增测试文件 `target/accept-31/discovery-file-a.bin`；不涉及产品代码/schema 改动。
