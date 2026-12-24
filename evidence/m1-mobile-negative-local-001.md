# 移动实例本地边界失败/恢复负向测试

- 时间：2026-12-24
- 范围：`m1-mobile-background` 2.3 的 Rust 本地实例部分（2.3-platform 真机/FFI 权限撤权后台单列 NOT_RUN）
- 新增测试 `mobile_instance_rejects_corrupt_store_without_overwriting_and_recovers_after_removal`：
  - 损坏 `messages.db`：`MobileInstance::open` 返回 `MobileError::Storage`，文件字节保持不变；
  - 移除损坏库：返回 `NotFound` 且不会自动创建数据库；
  - 创建有效空库后可重新打开并 snapshot，关闭/重复关闭后 snapshot 返回 `Closed`。
- 既有测试覆盖：缺失库 NotFound 不建库、open/snapshot 脱敏投递元数据、close 幂等、关闭后 Closed、重新 open。
- 验证：`cargo test -p asend-mobile --locked` 2 passed；全量 191 测试通过；fmt/check/clippy、OpenSpec strict 126/126。
- 限制：无 Android/iOS 原生壳/JNI/Swift/FFI、Keystore/Keychain、后台调度/推送、权限/撤权/账号切换/切网/低电量/系统终止真机验证；本证据不构成 2.3-platform、2.4 或 3.1 通过。
