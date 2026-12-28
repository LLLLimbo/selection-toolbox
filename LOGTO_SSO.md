# 选品工具箱 · Logto 单点登录

Google 用户可自助注册和登录。自 0.3.1 起，正式版和开发版均支持[管理员开通的密码账号](LOGTO_PASSWORD_LOGIN.md)，使用手机号或英文小写用户名登录。0.3.2 起，桌面端验证身份并自动打开对应工作区后，才开放选品、MCP 工具和后台业务。退出账号立即锁定工作区，保留本地数据、平台连接和任务配置。

桌面端作为 Logto 的原生应用，通过系统浏览器使用同一租户的单点登录会话。Google 授权与密码验证均在浏览器中完成。桌面端只信任 Logto 签发的身份，选品数据继续保存在本机。[Logto 登录体验](https://docs.logto.io/concepts/sign-in-experience)

## 1. 用户使用方式

| 场景 | 客户端行为 |
| --- | --- |
| 首次打开 | 点击「在浏览器中登录」打开系统浏览器，选择租户提供的登录方式。可以取消、重试或退出客户端。 |
| 首次登录或升级 | 新账号自动创建空工作区。原账号自动迁移已有选品库和平台连接。只有无归属的早期旧库需要核对账号，可选择导入、使用空白工作区、换账号或取消。 |
| 切换账号 | 侧栏或「平台账号连接」中的「切换账号」立即锁定当前会话并打开系统浏览器。取消、超时或验证失败时保留登录页。 |
| 再次启动 | 先在后台联网恢复会话，成功后进入选品候选池。若配置为最小化启动，保持托盘运行。需要用户操作时只提醒一次，定时任务不能唤起浏览器。 |
| 关闭主窗口 | 有效会话继续运行，MCP、选品任务和同步不受影响。重新打开时检查当前会话。 |
| 退出账号 | 立即回到登录页，暂停所有工具调用和后台业务。下次需主动点击登录并重新选择账号。 |
| 退出客户端 | 进程结束，保留有效的登录恢复凭据。仅在会话有效且工作区可写时执行原有的退出前备份。 |

点击侧栏底部的账号可打开「系统设置 → 平台账号连接」，查看本机工作区账号。已分配用户名或手机号的账号可以选择「管理密码」，先核对浏览器里的账号，再按 Logto 提示验证和改密。忘记密码请联系管理员。侧栏提供「退出登录」，平台连接页另有「授权 Google Drive」入口。登录本身不授权云盘，退出账号也不解除云盘授权。

## 2. 工作区归属

同一系统用户可使用多个工具箱账号，一次只打开一个工作区。身份使用经验证的 Logto `(iss, sub)`。修改原用户的手机号、用户名、邮箱、密码或登录方式均不影响归属。用相同标识重建账号不能继承工作区。[OIDC 用户标识规则](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability)

- **本机存储**按环境分开。每个账号的 SQLite、缓存、导出、设备标识和临时文件都位于 `workspaces/<身份摘要>/`。平台凭据和助手连接分别存放在系统钥匙串。身份摘要为原有规范编码的 SHA-256 值，打开工作区时核对目录、库内归属和钥匙串。绑定键缺失时，只有与库内摘要匹配的身份才可重建。冲突时保留原件并锁定目标。
- **升级**只允许匹配的身份迁移已绑定旧库。另一账号先登录也无法取得旧数据或旧平台连接。迁移中断后仅原身份可继续。升级备份保留在本区的 `upgrade_backup/` 中，旧版客户端不能直接打开新目录。
- **无归属旧库**在用户确认后才导入，不能从 Drive 邮箱推断归属。选择空白工作区不会认领旧库。该账号可在工作区仍为空时通过「平台账号连接」重新验证并导入。取消不取旧平台凭据。已缺失的凭据需要重新连接。
- **助手配置**保留已保存的任务偏好。升级后在各账号下重新同步助手连接、技能及定时任务。每个助手和工作区都有单独的连接 ID，任务仅使用对应连接。停用旧通用任务，登录会话变更后重新连接助手。
- **云盘**需要各账号分别授权。即使使用同一云盘，备份、报告和设备锁也按环境和工作区区分。恢复和接管都校验云端标签与库内归属。旧版备份仅通过手动查找进入恢复流程。无归属旧备份需要明确确认，云盘无法保证唯一认领时停止导入。旧版设备锁仍有效时保持只读。

详见[工作区与升级规则](MULTI_ACCOUNT_WORKSPACES.md)。

## 3. 身份服务配置

### 开发环境

[Ozon Selection Toolbox 开发应用](https://cloud.logto.io/la3ni0/applications/tidfap11o3uw1twspoggn/settings) 使用 Logto Cloud 默认域名。下列公开参数仅用于开发，不可作为生产环境的回退配置。

| 参数 | 值 |
| --- | --- |
| 应用类型 | 第一方 Native app，授权码模式，刷新令牌轮换开启 |
| Logto Endpoint | `https://la3ni0.logto.app` |
| `LOGTO_ISSUER` | `https://la3ni0.logto.app/oidc` |
| `LOGTO_APP_ID` | `tidfap11o3uw1twspoggn` |
| 注册回调 | `http://127.0.0.1/oidc/callback`，实际请求使用本次监听的临时端口 |
| 注册与登录 | 仅 [Google 社交连接器](https://cloud.logto.io/la3ni0/connectors/social/66f2tjvfk570c6yftlzyg) 可注册。预先开通的账号可用手机号或英文小写用户名配合密码登录。禁止自动关联，不启用短信登录。 |
| 账户中心 | 仅密码可编辑。用户名、手机号只读，用户不能自行分配登录名。 |
| Google OAuth 客户端 | [Google Auth Platform](https://console.cloud.google.com/auth/clients?project=gen-lang-client-0507119680) 中的 `Ozon Selection Logto`，类型为 Web 应用，受众为外部用户。保留独立的 Drive 桌面客户端 `Ozon Selection Desktop` |
| Google 授权回调 | `https://la3ni0.logto.app/callback/66f2tjvfk570c6yftlzyg`，只登记在 Web 客户端，使用 `openid profile email` 和 `select_account`，不开启第三方令牌保存 |
| [应用专属品牌](https://cloud.logto.io/la3ni0/applications/tidfap11o3uw1twspoggn/branding) | 浅色 `#076F93`、深色 `#61CEE3`，蓝绿圆环和标题由[登录页 CSS](resources/logto/sign-in.css)绘制 |

开发版使用固定的开发租户和独立的 `development` 数据目录、钥匙串命名空间、MCP 端点和启动项。Google 的回调必须与当前连接器地址[完全匹配](https://developers.google.com/identity/protocols/oauth2/web-server)。重新创建连接器会改变回调地址，需同步更新 Google Web 客户端。不要将 Google 的回调设置成桌面本机地址或共享演示地址。

### 生产环境

正式客户端使用独立的 [Logto Cloud 生产应用](https://cloud.logto.io/qz9x9c/applications/uurshdpavwfb6lao6gap1/settings)。开发版和正式版的用户标识分别归属各自的签发方。开发版登录不会绑定正式版工作区。

| 配置位置 | 正式值 |
| --- | --- |
| 租户 | `Ozon Selection Toolbox`，美国区，Free 方案，Logto 默认域名 |
| 应用 | 第一方 Native app，授权码模式，PKCE S256，启用刷新令牌轮换 |
| GitHub Actions 变量 `LOGTO_ISSUER` | `https://qz9x9c.logto.app/oidc` |
| GitHub Actions 变量 `LOGTO_APP_ID` | `uurshdpavwfb6lao6gap1` |
| 桌面回调 | `http://127.0.0.1/oidc/callback`，每次授权先监听[系统分配的本机端口](https://www.rfc-editor.org/rfc/rfc8252.html#section-7.3) |
| [登录与账户](https://cloud.logto.io/qz9x9c/sign-in-experience/sign-up-and-sign-in) | Google 可自助注册和登录，无需补填登录标识。仅管理员可开通手机号或英文小写用户名密码登录。关闭验证码登录、自助找回及自动关联 |
| [账户中心](https://cloud.logto.io/qz9x9c/sign-in-experience/account-center) | 密码可编辑，用户名和手机号只读。社交身份、个人访问令牌及其他字段的自助管理权限均关闭 |
| [Google 社交连接器](https://cloud.logto.io/qz9x9c/connectors/social/u0itd05jzhm0576qwj48i) | 独立 Web 客户端 `Ozon Selection Logto Production`，授权回调 `https://qz9x9c.logto.app/callback/u0itd05jzhm0576qwj48i`，使用 `openid profile email` 和 `select_account`，不保存第三方令牌 |
| [应用品牌](https://cloud.logto.io/qz9x9c/applications/uurshdpavwfb6lao6gap1/branding) | 浅色 `#076F93`、深色 `#61CEE3`，[登录页 CSS](resources/logto/sign-in.css)，保留 Logto 品牌标识 |

GitHub Actions 仓库变量只保存公开的签发方与原生应用 ID。Google Web 客户端密钥只配置在 Logto 连接器中。配置缺失或指向开发环境时，标签发布流程终止。未配置的本地 release 构建保持锁定。更换签发方会改变工作区归属键，不能作为常规域名切换操作。

Google 将浏览器送回 **Logto 的 HTTPS 地址**，Logto 才将浏览器送回 **桌面端的本机地址**。现有 Drive 桌面客户端、回调路径 `/oauth/callback` 和令牌各自独立。发布构建固定生产签发方及应用 ID，配置缺失时阻止发布，运行时禁止跳过登录。

## 4. 登录与续期

1. **发起登录。** 从固定的 HTTPS 签发方读取 OIDC Discovery 元数据，核对签发方。先监听回环地址，再打开系统浏览器。使用授权码模式、PKCE S256、每次独立生成的 `state` 和 `nonce`。首次交互使用 Logto 品牌页，选择密码或「通过 Google 继续」。不传 `direct_sign_in`，保留所有可用的登录方式。[Logto 直接登录](https://docs.logto.io/end-user-flows/authentication-parameters/direct-sign-in) · [OAuth 安全实践](https://www.rfc-editor.org/rfc/rfc9700.html#section-2.1.1)
2. **接收回调。** 仅接受预期 Host、端口、路径和 GET 方法，核对 `state`，拒绝重复参数与重放。忽略无关请求。一次只允许一笔登录，5 分钟超时，取消或超时后关闭监听，使旧回调失效。仅用相同的回调 URI 和本次 PKCE verifier 向 Logto 换取令牌。
3. **校验身份。** 使用 Rust [openidconnect](https://docs.rs/openidconnect/latest/openidconnect/) 的异步客户端，保留 `reqwest` 系统代理支持，协议请求禁用自动重定向。用签发方 JWKS 和允许的算法验证 ID Token 签名，检查 `iss`、`aud`、适用时的 `azp`、有效期、`nonce` 和 `sub`。验证成功且归属一致后才开放工作区。[ID Token 校验](https://openid.net/specs/openid-connect-core-1_0.html#IDTokenValidation)
4. **恢复登录。** 向 Logto 请求 `openid profile email phone offline_access`，交互授权包含 `prompt=consent`。旧会话不要求补授 `phone` 才能恢复。只将刷新令牌与必要的会话标识通过 `SecretStore` 存入专用钥匙串条目，访问令牌和 ID Token 仅驻留内存。无刷新令牌时只维持本次有效会话。[离线授权](https://openid.net/specs/openid-connect-core-1_0.html#OfflineAccess)
5. **续期。** 同一时刻只允许一次刷新，轮换后安全替换旧值。新 ID Token 按刷新规则验签并核对原身份。若未返回 ID Token，用新访问令牌从同一签发方的 UserInfo 核对 `sub`。身份不符、凭据被撤销或 `invalid_grant` 时立即锁定，要求重新登录。[刷新响应](https://openid.net/specs/openid-connect-core-1_0.html#RefreshTokenResponse) · [Logto 刷新令牌轮换](https://docs.logto.io/integrate-logto/application-data-structure)

**离线策略**为冷启动须联网验证。运行中短暂断网可用至当前会话到期，按访问令牌有效期和已返回 ID Token 到期时间取较早者。到期仍未续上即锁定。若刷新令牌已轮换而 UserInfo 请求遇到网络故障，仅在钥匙串保留新凭据供联网重试，在核实原身份前不解锁或延长会话。每次业务入口及系统休眠唤醒都检查期限。主动退出后禁止自动恢复。

**退出本机账号**先使本地会话失效，并在本机记录禁止自动恢复的状态。删除钥匙串中的恢复凭据，用内存中的刷新令牌限时请求撤销。撤销失败仍保持锁定，钥匙串清理失败则提示重试。只有下次主动登录并通过归属校验后才能重新启用自动恢复。

退出本机不主动结束浏览器中的 Google 会话或其他应用的 Logto 会话。下次主动登录使用 `prompt=login consent`，配合 Google 连接器的 `select_account` 让用户选择账号。仅调用浏览器退出端点不足以撤销离线授权。[Logto 退出机制](https://docs.logto.io/end-user-flows/sign-out) · [令牌撤销](https://www.rfc-editor.org/rfc/rfc7009.html)

## 5. 统一控制桌面、MCP 和后台任务

应用启动时默认为锁定。仅「身份有效、工作区归属匹配、业务初始化完成」的会话可接收业务请求。Drive 设备只读锁、助手选择和凭据白名单继续独立生效。

| 改动位置 | 设计要点 |
| --- | --- |
| [启动与托盘](crates/app/src/main.rs) · [运行时](crates/app/src/runtime/background.rs) | 将常驻的登录、托盘、IPC 监听与按会话创建的业务运行时分离。锁定阶段不初始化业务运行时，不打开业务库或启动业务循环。认证网络、回调、SQLite 和后台任务共用 `TokioBridge`，同步钥匙串操作放到阻塞线程池。 |
| [窗口](crates/app/src/app_shell.rs) · [状态](crates/app/src/state/store.rs) | 最外层按会话创建登录页或业务界面。验证前不构造六个业务视图、不调用 `refresh_store`。退出时销毁业务视图、清空数据与图片内存缓存，禁用快捷键和托盘备份。GPUI 仅接收异步通道传回的展示状态。 |
| [凭据](crates/core/src/credentials.rs) · [服务](crates/core/src/service.rs) | 在独立模块实现共享会话检查，所有业务入口获取当前会话的访问许可。只在许可有效时提供 `AppService`、数据库和业务凭据访问。登录状态不得由视图、助手参数或 SQLite 设置自行声明。 |
| [IPC](crates/mcp/src/ipc.rs) · [HTTP 备用入口](crates/mcp/src/http.rs) · [工具分发](crates/mcp/src/dispatcher.rs) | 按助手连接密钥和本次会话授权验证请求，HTTP 还需本机传输令牌。通过后执行 `authorize_assistant` 和工具逻辑。锁定时拒绝全部 16 个工具，包括 `ping` 和 `get_credential`。拒绝路径不读业务设置、不写业务库审计。保留 stdio 握手、发现和静态工具列表。 |

### 暂停与恢复

- **立即阻止新工作。** 退出或身份失效时，先关闭业务入口，撤销本次独立会话并取消其任务。每次提交写入、发起外部请求、交付凭据或更新 UI 前检查所属会话。迟到的登录、续期、Drive 授权和图片回调不得重新激活旧会话。
- **停止在途工作。** 取消店小秘同步及令牌刷新、Drive 心跳与快照、报告归档、租约清理和业务通知。等待已进入提交阶段的操作结束，回滚可取消的事务，关闭数据库连接后才能重新打开工作区。退出登录不触发最后一次备份。已经送达外部服务的请求无法撤回。
- **暂停自动任务。** 工作区已锁定、连接归属不符、授权已失效时返回 `AUTH_REQUIRED`。无效的连接凭据返回 `UNAUTHORIZED`。两套技能均立即结束本轮，不更换连接、不重放请求、不代登录、不上报失败。助手不接收 Logto 令牌。
- **恢复业务。** 登录成功后先复核 Drive 设备锁，再按读写权限启动一组任务。已连接 Drive 且无法核实设备状态时暂时只读，可重新检查或重新授权。退出时停止续约，其他设备按既有锁超时处理。对本机被中断的调研任务，在可写时作废旧租约并退回队列，不因退出增加失败次数。已有外部日程保持原配置，下一次触发时再执行，避免重复补跑。

**保护范围**为官方客户端及其业务接口。Antigravity 和 WorkBuddy 的定时器仍可能唤起外部助手，工具箱能拒绝后续调用，无法收回此前已交付的凭据或结束外部浏览器会话。应用登录也无法阻止有本机文件权限的人直接读取未加密的 SQLite 文件。多人共用电脑并需要限制本地文件访问时，请分别使用系统账号。

## 6. 验收标准

[密码账号联调](LOGTO_PASSWORD_LOGIN.md#登录验证)使用对应租户的无邮箱测试账号。交互式测试在临时工作区验证自动创建工作区、自动恢复、退出锁定和凭据清理，使用内存钥匙串。用户名和手机号码分别测试。不要在命令行传入密码。

调试版可运行 `cargo run -p ozon-selection-app`。开发租户的匿名发现和动态端口回调检查使用 `cargo test -p ozon-selection-app development_discovery_and_loopback_redirect -- --ignored`。正式租户使用上表两个环境变量，运行 `cargo test -p ozon-selection-app production_discovery_and_loopback_redirect -- --ignored`。这两项检查使用匿名 OIDC 请求，验证登录方式、注册策略、连接器和动态回调，不创建用户，不打开工作区。常规测试使用内存钥匙串、模拟服务、临时密钥和临时选品库。

| 交付项 | 通过条件 |
| --- | --- |
| 身份服务与桌面登录 | Windows、macOS 的真实测试租户均完成首次注册、已有浏览器会话登录、换账号、重启恢复与退出。Google 授权页无 Drive 权限。端口被占、取消、超时和代理网络异常均可重试。 |
| 身份校验与会话 | 模拟 OIDC 服务覆盖错误签名、错误签发方或受众、过期令牌、错误 `state` 或 `nonce`、重复回调、并发刷新、轮换失败、断网与休眠唤醒。退出与刷新并发时，重启也不会恢复已退出的会话。 |
| 工作区与升级 | 使用旧版测试库验证原账号自动迁移、新账号先登录、取消导入、迁移中断重试、跨账号快照被拒。回归 Drive 手动恢复和设备接管。 |
| 业务暂停 | 覆盖未登录冷启动、最小化启动、重复启动、退出登录、会话失效、重新登录。对 IPC 和 HTTP 使用有效本机令牌逐一调用全部工具。验证已建连接也被拒绝、后台业务请求停止、托盘无法备份、原任务不会重复启动。 |
| 发布 | 两份 `mcp-contract.md` 同步错误语义，更新两套 Skill 及已安装助手的升级指引。执行 `cargo xtask pack-skills`、`cargo xtask check-contracts` 和 `cargo xtask harness full`。同步更新 README、官网、隐私政策和条款，说明强制登录、身份数据接收方、退出和账号恢复方式。 |

日志、审计、报告、快照和 MCP 响应均不得包含登录令牌、授权码、完整回调 URL、PKCE verifier 或客户端密钥。联调与自动测试使用独立测试账号和临时数据目录，验证登录过程不会把选品数据发送给 Logto。
