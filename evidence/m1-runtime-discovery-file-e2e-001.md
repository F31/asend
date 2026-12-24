# Windows 桌面运行时发现 → CLI 自动文件发送端到端验证（本机）

- 时间：2026-12-24
- 环境：宿主机 Windows x64 上运行新 `asend-desktop-new.exe serve` 与 `asend-cli.exe`；桌面运行时 `data_dir=C:\tmp\asend-rt\recv`，控制监听 `127.0.0.1:49310`，`discover_listen=127.0.0.1:49314`，未显式传 `data_listen`（自动绑定 49311）；发送端 CLI `data_dir=C:\tmp\asend-rt\send`。
- 步骤与结果：
  - `asend-cli.exe discover --addr 127.0.0.1:49314` 输出 `nearby addr=127.0.0.1:49310 alias=asend-desktop instance=c040...`；
  - `send-file --data-dir C:\tmp\asend-rt\send --discover 127.0.0.1:49314 --domain 111... --peer 121... --trust 333...:343...:c040... --file C:\tmp\asend-rt\source.txt` 成功，返回 `SAVED transfer_id=0300000000002ec018f451e57773ca4c manifest_id=563e6a... final_digest=548a70... route_epoch=1`；
  - 桌面运行时 `/api/v1/files` 显示 incoming `SAVED`、`saved_evidence=true`、`final_digest_present=true`、`total_bytes=35`；
  - `/api/v1/files/events` 顺序 `LIST→ARMED→SAVED` incoming；
  - 输出文件 `C:\tmp\asend-rt\recv\files\output\source.txt` 内容 `desktop-runtime-discovery-file-2026` 一致。
- 说明：首次选 49210 端口时 Windows 报端口占用（环境中已有监听），换用 49310/49314 后通过；不影响代码路径。
- 清理：已停止 Windows 桌面进程并删除临时目录。
- 限制：本机 Windows 回环端到端，不替代第二台笔记本真实跨机 UDP 广播/防火墙验证；真实跨机 NVR 仍 NOT_RUN。
