# 真实双机文件传输：WSL → Windows 笔记本

- 时间：2026-12-24
- 环境：WSL2 Linux x64 发送（`111111.../121212...`，endpoint `089589...a00`）→ 另一台 Windows 11 x64 笔记本 `192.168.124.18`（`222222.../232323...`，endpoint `c6e8ed...bf5f`），使用局域网 TCP `49210/49213`。
- 传输：`asend-cli send-file` → 笔记本 `asend-cli receive-file`，文件 `/tmp/asend-dual-file.txt` 29 字节。
- 结果：
  - 笔记本输出 `asend-receive-file ready control_addr=0.0.0.0:49210 data_addr=0.0.0.0:49213`；
  - 笔记本保存：`saved transfer_id=030000000035b8cd18f436dcf651ec79 manifest_id=a56fff10b34ca5534113ca184f66fae72cdd956f91088015c9708bd6a1085b60 final_digest=bc55711ac7985b3a3a61354e06a1854d3900a8e7def1ec8d8cc1ec5f71c5b07d route_epoch=1 output_dir=C:\asend\data-b\files\output`；
  - WSL 发送端相同 transfer_id/manifest_id/final_digest，`asend-send-file saved`；
  - 两端摘要一致，文件经真实 TLS 控制通道 + D 数据通道传输。
- 过程问题与修复：此前配对服务端口受到非 TLS 探测导致 `InvalidContentType`，已由 `97fbc22` 修复为忽略无效连接并在超时前重试；配对窗口 120 秒过期后改用显式指纹 `--trust` 直接 `send-file`/`receive-file`（无需完成配对会话）。
- 限制：仅验证了单方向 CLI 文件发送；反向（笔记本→WSL）、Windows 桌面运行时真实双机、断电/弱网/撤权回归仍待做；真实物理双机证据已取得。

## 反向传输：Windows 笔记本 → WSL

- 笔记本 `asend-cli send-file` → WSL `asend-cli receive-file`，目标 `192.168.124.5:49210/49213`，文件 `C:\asend\return.txt` 25 字节（内容 `laptop-to-wsl-return-2026`）。
- 结果：笔记本 `saved transfer_id=0300000000006f3c18f43705ab63a41c manifest_id=0c6f559089a9fd9d897b88505ba385b75d2da36f6f16d15853a2273441514bb1 final_digest=7f7399735e06034363307851bb0aa55dc9daac925f06260b202e4d8c49242851 route_epoch=1`；WSL 接收端相同 transfer_id/manifest_id/final_digest，输出 `/tmp/asend-data-a/files/output/return.txt`，内容逐字节一致。
- 宿主机临时防火墙规则 `asend host dual test` 已清理；笔记本测试规则可完成后续桌面/负向测试后清理。

## 负向：错误端点指纹

- 笔记本向 WSL 发送 `wrong-fp.txt`，仅将 `--trust` 接收端指针末尾 `00` 改为 `01`。
- 笔记本结果：`asend-send-file failed: tls error: unexpected error: peer SPKI fingerprint mismatch`。
- WSL 接收端结果：`tls error: received fatal alert: HandshakeFailure`；输出目录只有先前合法 `return.txt`，不存在 `wrong-fp.txt`。
- 结论：证书 SPKI 固定校验在文件传输前拒绝错误指纹，未发生未授权写入。
