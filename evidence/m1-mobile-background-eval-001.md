# M0.4dc m1-mobile-background 平台/框架/隐私/依赖评估

- 日期：2026-12-22
- 范围：`m1-mobile-background` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**评估文档，非实现/非真机验收；2.2/2.3/2.4/3.1 仍 NOT_RUN。**

## 产出

- `openspec/changes/m1-mobile-background/platform-review.md`：
  - 平台选型：Android Kotlin + iOS Swift 原生壳 + 独立 FFI 桥接 crate（不进入核心默认依赖）；跨平台框架不作首选；具体第三方桥接许可/体积待 2.2 复核。
  - 推送仅可选唤醒/提醒（FCM/APNs），令牌不证明身份/权限/持久收件；后台受 Doze/BGTask/系统终止限制，前台恢复先核权。
  - 网络默认仅局域网/Wi-Fi，切蜂窝/按量付费需显式策略；低电量/后台不降低交付标准，未知不回退为成功。
  - 隐私：每安装独立凭据、平台安全存储优先、账号切换/撤权清理受控视图与通知、默认关闭蜂窝/推送/远程/历史同步、日志脱敏。
  - 核心接口缺口：只读快照/分页、动作结果查询、权限刷新与恢复核验、FFI 错误码映射。
- 任务勾选：`m1-mobile-background` 2.1；任务进度 3/7。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 119 passed, 0 failed |

## 未测项/限制

- 未实现 FFI 桥接或移动原型；未验证 Android/iOS 真机后台、系统终止、推送乱序/丢失、切网、低电量、权限、Keystore/Keychain。
- 未执行 2.3 负向/恢复测试、2.4 真机/模型证据、3.1 联合验收；不得将评估视为阶段通过。

## 回退

- 删除 `openspec/changes/m1-mobile-background/platform-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
