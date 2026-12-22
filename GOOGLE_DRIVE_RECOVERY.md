# Google Drive 授权与工作区恢复

## 恢复写入与备份

1. 如果提示授权已失效，选择「重新授权 Google Drive」，在浏览器中使用原备份账号授权。如果提示网络中断或限流，连接恢复后选择「重新检查云盘」。
2. 待工作区恢复写入后，在「系统设置 → 云端备份与恢复」选择「立即备份快照」。
3. 确认列表中出现本次手动备份，核对备份时间。无需还原快照来验证上传。

v0.3.2 在刷新令牌失败时可能仍显示已授权。Google 令牌端点在刷新阶段返回 HTTP 400 和 `invalid_grant` 时，原授权已无法续期。故障发生在获取设备锁之前，无法据此判断其他设备或云端快照的状态。Google 对外部测试版的这类授权设置 [7 天期限](https://support.google.com/cloud/answer/15549945?hl=zh-Hans)，但仅凭该响应无法区分测试授权到期、限时授权到期和[授权被撤销等原因](https://developers.google.com/identity/protocols/oauth2#expiration)。

## 用户可见状态

| 状态 | 可用操作 |
| --- | --- |
| 授权已失效或未获得离线授权 | 在顶部或「系统设置 → 平台账号连接」选择「重新授权 Google Drive」，选用原备份账号。工具箱登录和云盘授权相互独立。 |
| 网络中断、超时、限流或服务暂不可用 | 保留现有授权。网络恢复或限流解除后，选择「重新检查云盘」，也可等待下一次心跳。 |
| 系统钥匙串、应用配置或组织权限异常 | 按提示解锁钥匙串、检查客户端配置或联系管理员。 |
| 旧版设备锁仍有效 | 退出所有旧版客户端，等待最后一次心跳满 15 分钟，再重新检查。 |
| 其他设备持有当前工作区的有效锁 | 可查看快照。需要在本机操作时选择「同步最新数据并切换为本机操作」。接管仅针对已确认的持锁设备。 |
| 锁归属或内容异常 | 保持只读，不自动覆盖、删除或接管。 |
| 本机持锁且授权有效 | 可写入并备份。「系统设置 → 云端备份与恢复」显示当前工作区的快照，上传成功后自动刷新。时间按本机时区显示。 |

已失效的授权必须由用户重新同意。无需删除钥匙串记录、手动移除锁、重建 OAuth 客户端或更改 Google 项目的发布状态。

## 授权与写入边界

- [请求处理](crates/core/src/drive/request.rs)只在刷新端点明确返回 HTTP 400 和 `invalid_grant` 时将响应判为授权失效。授权码交换失败、缺少错误字段、网关错误和限流分别处理。对可重试的读取及明确的临时刷新错误最多[退避重试](https://developers.google.com/workspace/drive/api/guides/handle-errors)两次。文件接口遇到 401 时，每次操作最多强制续期一次，只重发被拒绝的请求。日志不包含请求体、响应原文、账号标识或凭据。
- [工作区运行时](crates/app/src/runtime/drive.rs)合并并发刷新和核验，在系统钥匙串标记被拒绝的授权。旧请求完成后才允许替换绑定。Google 返回 [`refresh_token_expires_in`](https://developers.google.com/identity/protocols/oauth2/native-app) 时保存已知到期时间并提前 3 天提醒。缺失该字段时不推算 7 天期限。
- [授权回调](crates/app/src/runtime/oauth.rs)验证会话、离线授权、应用数据权限和已验证的 Google 邮箱。优先校验 Google 账号 ID，旧记录只有邮箱时比较完整邮箱，两者都缺失时要求明确确认。取消、选错账号或缺少刷新令牌时保留原绑定。新授权可在只读状态下写入当前工作区的钥匙串。设备核验失败仍保留新授权。
- [工作区服务](crates/core/src/service/drive.rs)分别管理授权和设备锁。已关联工作区在初次核验、核验失败、锁过期或被占用时拒绝业务写入、MCP 写操作和备份。未关联工作区可正常本地写入。5 分钟一次的例行核验保留尚未过期的本机写入权。[设备锁](crates/core/src/drive/locks.rs)写入结果不明时回读比对设备与心跳。核验通过后才更新数据库内的脱敏提示和到期时间。
- [顶部提示](crates/app/src/components/banners.rs)、[设置页](crates/app/src/views/settings/credentials_cloud.rs)和托盘共享工作区状态。列表加载失败提供「重新加载」，仅成功取得空列表后显示暂无备份。

## 回归覆盖范围

| 测试 | 覆盖内容 |
| --- | --- |
| [OAuth 与文件接口](crates/core/tests/drive_oauth.rs) | 兼容旧凭据、令牌轮换、权限和身份核验、错误分类、脱敏、临时故障重试 |
| [工作区文件隔离](crates/core/tests/workspace_drive.rs) | 条件写冲突、写入后响应丢失、并发及损坏的锁、旧备份归属、快照保留、报告归档 |
| [桌面运行时](crates/app/src/runtime/drive_tests.rs)和[恢复](crates/app/src/runtime/restore_tests.rs) | 失效授权跨重启停止重试、并发续期、会话退出、重新授权、读写保护、备份与实际压缩数据库还原 |
| [桌面状态](crates/app/src/state/drive.rs)和[MCP](crates/mcp/tests/assistant_routing.rs) | 操作入口、到期提示、本机时间、只读拦截和恢复 |

常规回归使用本机 HTTP 模拟服务、内存凭据和临时数据库。[系统钥匙串集成测试](crates/core/src/credentials/native_test.rs)使用独立的临时服务及测试凭据。

[工作区关闭](crates/core/src/db.rs)会等待 SQLite 连接全部释放，包括关闭期间归还的连接。[Windows 文件占用保护](crates/core/src/workspace/files.rs)对关闭后短暂的文件访问冲突进行有限重试。持续拒绝访问时保留原文件并返回错误。

访问令牌过期 8 天的场景验证客户端续期与备份逻辑。正式版长周期验收仍需同一份真实新授权跨过第 7 天后成功续期、续锁和备份。
