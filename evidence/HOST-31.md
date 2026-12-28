# HOST-31 Windows x64 Plan B 原生 MSVC 发布二进制构建与可拷贝包

2026-12-27，任务 **HOST-31**（按方案 B 准备 Windows 笔记本最小运行环境：在当前 Windows/WSL 主机用原生 MSVC 构建最新工作树 release 二进制，打包 `.exe` + 运行库 + 校验和，目标机无需安装 Rust/Visual Studio）。基线 `3140687`（工作区含 HOST-19～HOST-30 未提交改动）；未提交、未推送。

## 1. 构建环境与命令

- Windows 侧工具链：Rust 1.96.0 `x86_64-pc-windows-msvc`（`C:\Users\32791\.rustup\toolchains\1.96.0-x86_64-pc-windows-msvc`）
- 链接器环境：Visual Studio 2022 Community `VC\Auxiliary\Build\vcvars64.bat`（MSVC v143）
- Cargo registry 缓存：`E:\projects\nai\target-windows\tool-cache\cargo`
- 目标目录：`E:\projects\asend\target\native-win-release`
- 构建脚本：`target/win-build.bat`（临时构建脚本，非产品源码）
- 命令：`cargo.exe build --release -p asend-cli -p asend-desktop --locked --offline -j 1`（`CARGO_INCREMENTAL=0`）
- 结果：退出 **0**，`Finished release profile [optimized] target(s) in 11m 32s`（`evidence/HOST-31/build-msvc-release.log`）

## 2. 产物校验（真实 Windows 内核经 WSL interop 冒烟）

- `target/native-win-release/release/asend-cli.exe`：PE32+ x86-64 Windows 控制台，8.4M
  - SHA-256 `bd03e4f7345a6f086737694530108b7406cb8d5d49e5a3cba15b656dc094d95b`
- `target/native-win-release/release/asend-desktop.exe`：PE32+ x86-64 Windows 控制台，11M
  - SHA-256 `801ec660cbc964985cc2b8d5722169a8947a2d4101b8faebaf26d48925f940bb`
- 导入依赖：系统 DLL（KERNEL32/WS2_32/ADVAPI32/ntdll/bcrypt/bcryptprimitives/UCRT `api-ms-win-crt-*`）及 `VCRUNTIME140.dll`；已随包附带 VS 2022 14.44 x64 `vcruntime140.dll`（SHA-256 `d5e4d9a3e835fa679450145d6a7d94e36573a509317111904d9b3712c30d9066`），目标 Windows 10/11 无需安装 Rust 或 Visual Studio。
- 冒烟结果：
  - `asend-cli.exe capabilities` 退出 0，输出 `profile=headless ...`（`evidence/HOST-31/cli-capabilities.log`）
  - `asend-desktop.exe capabilities` 退出 0，输出 `profile=desktop ...`（`evidence/HOST-31/desktop-capabilities.log`）
  - `asend-cli.exe config-check --concurrency 4 --sample-ms 50 --shutdown-ms 500` 退出 0，输出 `config ok ...`（`evidence/HOST-31/cli-config-check.log`）
  - `asend-cli.exe group-save` 在 Windows 路径 `E:/projects/asend/target/win-accept-31` 退出 0（`group saved epoch=1 members=1`，`evidence/HOST-31/cli-group-save.log`）；`group-show` 退出 0 返回 epoch=1/1 成员（`evidence/HOST-31/cli-group-show.log`）
  - `--help` 返回 2 与 usage 属预期（`evidence/HOST-31/cli-help.log`、`desktop-help.log`）

## 3. 可拷贝包

- 目录：`target/hosting-plan-b-windows-x64/`
  - `asend-cli.exe`
  - `asend-desktop.exe`
  - `vcruntime140.dll`
  - `SHA256SUMS.txt`
  - `README-WINDOWS.txt`
- 压缩包：`target/hosting-plan-b-windows-x64.zip`（约 7.5M）
- 目标笔记本（Windows 10/11 x64）无需 Git/Rust/VS/Node/Python；解压后保持 `vcruntime140.dll` 与 `.exe` 同目录，校验 SHA-256 后即可运行。

## 4. 目标机部署步骤

1. 将 `target/hosting-plan-b-windows-x64.zip` 复制到笔记本并解压至 `C:\asend-bin`；
2. 解压后核对 `SHA256SUMS.txt`；
3. 创建独立数据目录 `C:\asend-acceptance\data`（不要复制旧机器密钥/绑定/SQLite）；
4. 运行 `asend-cli.exe capabilities`、`config-check`、`group-save/group-show` 冒烟；
5. 放行局域网防火墙端口（如 `40400/TCP`）后，运行 `asend-cli.exe node --listen 192.168.124.18:40400 ...` 或 `pair --listen ...`；
6. `asend-desktop.exe serve --bind` 仍只绑定 loopback，不暴露 LAN；
7. 真实双机验收记录双方构建 SHA-256、平台、数据目录、端口与命令输出。

## 5. 边界与 NOT_RUN

- 本轮仅在当前主机的真实 Windows 内核（经 WSL interop）完成 release 构建与冒烟；**未**在 192.168.124.18 笔记本实机运行，未做真实双机网络/防火墙/配对/托管验收；笔记本到位后需按 README 验证并另记证据。
- 未构建 Windows 安装包/服务化/签名；未做 Windows ACL/FAT/长时高并发；未测试导出包在无 VC 运行库的干净机器（若目标系统更旧且缺 UCRT，可安装 VC++ Redistributable 或后续以 `+crt-static` 重建）。
- 真实跨机/断电/容量/平台远程控制面仍 **NOT_RUN**。

## 6. 回退方式

- 删除 `target/hosting-plan-b-windows-x64/`、`target/hosting-plan-b-windows-x64.zip`、`target/win-build.bat` 与 `target/native-win-release/`、`target/win-accept-31/` 即可移除本机构建产物；
- 还原 `WORK.md` 与 `evidence/HOST-31*`；不改任何产品源码/schema/协议。

## 7. 真实双机消息验收（2026-12-27，Windows 笔记本）
- 当前主机 WSL/Linux 地址：`192.168.124.5`；Windows 笔记本地址：`192.168.124.18`；同一网段。
- 网络检查：`ping 192.168.124.18` 成功；TCP `192.168.124.18:40400` 成功（约 20.6 ms）。
- 真实配对：笔记本 `pair --listen 192.168.124.18:40401` 与当前主机 `pair --addr 192.168.124.18:40401` 双向交换代码并各自输入 `yes`；双方验证码 `239520` 一致；当前主机输出 `asend-pair confirmed peer=49801f90... bindings=1`（`evidence/HOST-31/pair-a.log`）；双方 bindings 初始为 `Pending`（有效期 300s）。
- 第一次使用过期 Pending 绑定发送失败：`peer closed connection without sending TLS close_notify`（配对后等待超过 300s，节点仍显示 `trusted=1` 统计包含过期记录；本卡未修复该显示，留作后续观察）。
- 笔记本重启节点并显式 `--trust 1111...:1212...:ccafb480...`（对当前主机 endpoint）；节点 ready `listen=192.168.124.18:40400 accept=on trusted=1`。
- 当前主机真实发送：
  `asend-cli send --data-dir target/accept-31/peer-a --addr 192.168.124.18:40400 --domain 1111... --peer 1212... --trust 2222...:2323...:4980... --to-domain 2222... --to-peer 2323... --text "real dual-machine hello 2026-12-27"`
  退出 0：`sent message=01000000000010bb18f4ff883dd27337 result=2 endpoint=49801f90... state=delivered`（`evidence/HOST-31/dual-machine-send-a.log`）。
- 笔记本节点窗口输出（用户粘贴，`evidence/HOST-31/dual-machine-recv-b.log`）：
  `asend-node accepted peer=ccafb480fd00c1fc6ef8623fe944371539bcc13391786c8963ffcbf974913edf`
  `asend-node envelope duplicate=false count=1 receipt=true`
  （此前一行 `tls handshake eof` 来自原始 TCP 端口探测，不是业务消息错误。）
- 结论：真实双机（Linux/WSL 主机 ↔ Windows 笔记本，经真实局域网 IP）消息业务握手、绑定激活、单条消息送达、接收端 `count=1 receipt=true` 与发送端 `state=delivered` 已验证通过。仍非 HOSTING ND06～47 全量验收，文件传输/托管/断电/容量仍待执行。

## 8. 真实双机文件传输验收（2026-12-27，Windows 笔记本）
- 笔记本停节点后启动 `receive-file --data-dir C:\asend-acceptance\node-b --control-listen 192.168.124.18:40410 --data-listen 192.168.124.18:40411 --trust 1111...:1212...:ccafb480...`；当前主机自动重试 `send-file` 第 8 次成功（`evidence/HOST-31/send-file-a.log`），文件为 `target/accept-31/dual-machine-file-a.bin`（`real dual-machine file transfer bytes 2026-12-27\n`，原始 SHA-256 `3577208fbd52c50c9435ef7ace722b027a9f72be2b39717c0ff57ae9d7b830ee`）。
- 当前主机发送结果：`asend-send-file saved transfer_id=5d0e6245ec4ff4b4f7cc4a885ae991f3 manifest_id=20eb42b091027dbbd8bbdc6ff2053fa5cf6185bbdc50aec8644ad25da6175e4c final_digest=891d086399fd1482e6ac38f78b34f38f69ba3d4bbab51d8015dee5ab3b031c38 route_epoch=1`。
- 笔记本接收端输出（用户粘贴，`evidence/HOST-31/dual-machine-recv-file-b.log`）：`asend-receive-file saved transfer_id=5d0e6245ec4ff4b4f7cc4a885ae991f3 manifest_id=20eb42b091027dbbd8bbdc6ff2053fa5cf6185bbdc50aec8644ad25da6175e4c final_digest=891d086399fd1482e6ac38f78b34f38f69ba3d4bbab51d8015dee5ab3b031c38 route_epoch=1 output_dir=C:\asend-acceptance\node-b\files\output`。
- 说明：双方 transfer_id/manifest_id/final_digest/route_epoch 一致，接收端报告 SAVED 并输出到 `files\output`；笔记本 `certutil -hashfile C:\asend-acceptance\node-b\files\output\dual-machine-file-a.bin SHA256` 输出 `3577208fbd52c50c9435ef7ace722b027a9f72be2b39717c0ff57ae9d7b830ee`，与发送端原始文件 SHA-256 完全一致（`evidence/HOST-31/dual-machine-file-recv-sha256-b.log`）。
- 真实双机消息与文件传输均已基于当前工作树二进制完成本地回环之外的真实 LAN 验证；仍非 HOSTING ND06～47 全量 / 断电 / 容量 / 跨实现验收。
