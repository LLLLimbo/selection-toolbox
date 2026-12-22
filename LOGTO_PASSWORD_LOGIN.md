# 选品工具箱 · 账号密码登录

保留 Google 自助注册和登录，新增管理员开通的**手机号 + 密码**和**英文小写用户名 + 密码**。两种登录名共用一个输入框。已有 Google 用户可在原账号上增加密码登录方式，继续使用原工作区。

[生产租户](https://cloud.logto.io/qz9x9c/sign-in-experience/sign-up-and-sign-in)和[开发租户](https://cloud.logto.io/la3ni0/sign-in-experience/sign-up-and-sign-in)均已启用密码登录。两个环境的用户、工作区与登录状态相互独立。正式用户请使用 [0.3.1 或更高版本](https://github.com/LLLLimbo/selection-toolbox/releases/latest)。

桌面端沿用 [Logto Cloud 原生应用与系统浏览器授权](LOGTO_SSO.md)。密码只在 Logto 托管页输入。0.3.1 不新增业务后端、本地密码库、短信服务或密码账号自助注册。

## 用户入口

| 位置 | 用户看到的内容 |
| --- | --- |
| 桌面登录页 | 主按钮「在浏览器中登录」。提示支持手机号、英文小写用户名或 Google 账号。密码账号由管理员开通。 |
| 浏览器登录页 | 「用户名 / 手机号」「密码」「登录」和「通过 Google 继续」。首次使用 Google 可注册。输入未开通的账号不会创建用户。新用户可按租户提示设置两步验证。 |
| 首次登录 | 0.3.2 起自动打开本账号的工作区。升级时原账号保留旧数据和平台连接。只有无账号归属的旧库需要核对邮箱、用户名或脱敏手机号后选择是否导入。 |
| 系统设置 → 平台账号连接 | 「当前工作区账号」。已有登录名的用户可点「管理密码」，在浏览器核对账号后选择密码旁的「更改」。仅使用 Google 的用户看到「如需开通密码登录，请联系管理员。」Google Drive 备份仍需独立授权，账号可以不同。 |
| 切换账号 | 点击侧栏或「平台账号连接」中的「切换账号」，浏览器验证成功后打开所选账号的工作区。其他身份无法继承原工作区。 |

## 账号开通与恢复

| 场景 | 规则 |
| --- | --- |
| 新密码用户 | 管理员核实身份、查重后，在[生产用户管理](https://cloud.logto.io/qz9x9c/users)选择「添加用户」。开发版使用[开发用户管理](https://cloud.logto.io/la3ni0/users)。手机号和用户名至少提供一项，无需 Google 账号或邮箱。用户应使用获配的登录名登录，另用 Google 注册会产生独立身份。 |
| 已有 Google 用户 | 在原 Logto 用户上补充登录名，保留 Google 连接。尚无密码时生成初始密码。已有密码时沿用，避免重复建号或覆盖密码。 |
| 同时有两种登录名 | 同一用户的手机号、用户名共用一个密码。更换登录名或密码不改变工作区归属。 |
| 登录名已占用 | 暂停分配并核对原账号。禁止按同名、同号或同邮箱自动合并，不转移工作区。 |
| 初始密码 | 使用控制台生成的随机密码，通过已核实的私密渠道单独交付。建议用户首次登录后立即修改。控制台只展示一次，密码本身仍可重复使用，直至修改或重置。 |
| 忘记密码或换号 | 管理员通过原有可信渠道核验身份，在原用户上重置密码或修改号码。不能只凭报出的手机号、用户名或本机截图重置。疑似泄露时同时撤销相关会话及第一方授权。 |

英文登录名仅允许小写字母，区分大小写，沿用 Logto 的 1–128 字符范围。校验规则为 `^[a-z]{1,128}$`。例如 `linmei` 合法，`LinMei`、`linmei2` 和 `lin_mei` 不合规。管理端写入可能绕过租户的附加用户名策略，管理员开通和改名时也要核对格式。[用户名策略](https://docs.logto.io/end-user-flows/sign-up-and-sign-in/username-policy)

手机号使用 Logto 的 `primaryPhone` 字段，按国家或地区区号和本地号码登记。中国大陆号码选择 `+86`，登录时可切换区号。管理员在登记、换号时核实号码归属。密码登录只校验密码，不证明用户当前持有 SIM 卡。[登录标识与验证方式](https://docs.logto.io/end-user-flows/sign-up-and-sign-in/sign-in) · [用户管理](https://docs.logto.io/user-management/manage-users)

## Logto Cloud 登录配置

| 配置项 | 生产与开发租户 |
| --- | --- |
| 注册 | 保留 `SignInAndRegister`，`signUp.identifiers` 和 `signUp.secondaryIdentifiers` 均为空，`signUp.password`、`signUp.verify` 均为 `false`。Google 是唯一公开注册入口。关闭整个租户的注册会影响新 Google 用户。 |
| 登录 | `signIn.methods` 仅含 `username`、`phone`，均为 `password=true`、`verificationCode=false`、`isPasswordPrimary=true`。保留 Google 社交连接器，不启用邮箱登录。 |
| 社交登录 | 保持 `skipRequiredIdentifiers=true`、`automaticAccountLinking=false`。Google 用户无需补填手机号、用户名或密码。 |
| 用户名策略 | 只允许小写字母，关闭大写、数字、下划线。策略不会追溯修改旧用户名。 |
| 账户中心 | 启用托管账户中心和 Account API。仅允许编辑密码，用户名和手机号只读，禁止用户自行添加或更改登录名、解绑 Google。客户端打开当前租户的 `/account/security?ui_locales=zh-CN`。该页同时展示账号和密码操作。 |
| 密码保护 | 拦截泄露密码、重复或连续字符、用户信息。保留默认标识符失败锁定。由管理员核验后重置，不启用短信或邮件自助找回，不设置依赖验证码的强制密码过期。 |

生产租户已启用[账户中心](https://cloud.logto.io/qz9x9c/sign-in-experience/account-center)，未配置短信连接器。预先登记的手机号仅用密码登录，无需短信连接器。Google 连接器不保存第三方令牌。开发租户的 reCAPTCHA 处于关闭状态。[注册方式](https://docs.logto.io/end-user-flows/sign-up-and-sign-in/sign-up) · [短信连接器](https://docs.logto.io/connectors/sms-connectors) · [Logto reCAPTCHA Enterprise](https://docs.logto.io/security/captcha/recaptcha-enterprise)

托管改密操作需要近期身份验证。浏览器中的账号可能与桌面不同，用户应先核对账号。桌面端只打开固定租户的页面，不在 URL 中传入登录名或令牌，不根据网页返回值切换工作区。[托管账户中心](https://docs.logto.io/end-user-flows/account-settings/by-account-center-ui) · [密码策略](https://docs.logto.io/security/password-policy) · [登录失败锁定](https://docs.logto.io/security/identifier-lockout)

## 客户端身份与数据

- [登录页](crates/app/src/login.rs) 和 [账号设置](crates/app/src/views/settings/credentials_cloud.rs) 共用当前会话的账号信息。单一浏览器入口保留 Logto 单点登录，不指定直达 Google。
- [OIDC 客户端](crates/app/src/runtime/auth/provider.rs) 使用授权码与 PKCE S256，请求 `openid profile email phone offline_access`。`phone` 只向 Logto 请求，不扩大 Google 或 Drive 授权。[Logto 声明与授权范围](https://docs.logto.io/developers/custom-id-token)
- [账号展示](crates/app/src/runtime/auth/profile.rs) 优先使用邮箱，其次为小写用户名、脱敏手机号或显示名。只有实际的 `username` 或 `phone_number` 能启用密码管理入口。`preferred_username` 可用于显示，不能单独用于确认归属或开启密码管理。[Logto 用户数据](https://docs.logto.io/user-management/user-data)
- 缺少登录标识时可通过同一签发方的 UserInfo 补齐，返回的 `sub` 必须与已验证身份一致。新建工作区或导入无归属旧库需要可核对的邮箱、用户名或脱敏号码。已绑定的原身份可使用「工作区账号」作为备用名称，旧会话不需要补授手机号权限。
- [工作区归属](crates/core/src/workspace.rs) 仅使用验证后的 `(iss, sub)`。登录名变更、密码重置和续期均不改变归属。桌面端不接收密码或管理密钥。完整登录号码不写入选品库、日志、报告、快照或 MCP 响应。无需 SQLite 迁移。

## 登录验证

生产测试使用[正式版的公开参数](LOGTO_SSO.md#生产环境)设置当前进程的 `LOGTO_ISSUER` 和 `LOGTO_APP_ID`。交互式测试使用对应租户的独立测试账号，密码只在浏览器的 Logto 页面输入。

| 命令 | 范围 |
| --- | --- |
| `cargo xtask harness full` | 合约、代码检查、模拟认证、归属、会话、快照、MCP 和客户端测试。不会执行外部租户测试。 |
| `cargo test -p ozon-selection-app development_discovery_and_loopback_redirect -- --ignored` | 开发租户登录与注册方式、用户名策略、Google 连接器、OIDC Discovery 和动态回调。无需真实账号。 |
| `cargo test -p ozon-selection-app production_discovery_and_loopback_redirect -- --ignored` | 匿名验证生产租户的相同登录与注册约束、生产 Google 连接器、品牌和动态回调。 |
| `cargo test -p ozon-selection-app development_browser_password_lifecycle -- --ignored --nocapture` | 用不含邮箱的独立开发账号在系统浏览器登录，验证账号展示、自动创建工作区、恢复、退出锁定与凭据清理。仅手机号和仅用户名各运行一次。 |
| `cargo test -p ozon-selection-app production_browser_password_lifecycle -- --ignored --nocapture` | 使用无邮箱的生产测试账号验证用户名或脱敏手机号展示、生产改密链接、独立工作区、恢复、退出锁定与凭据清理。 |
| `cargo test -p ozon-selection-app development_password_window -- --ignored --test-threads=1` | Windows 交互式界面。登录后进入临时工作区，检查侧栏和「管理密码」，退出登录后关闭窗口。 |

交互式测试仅在调试测试构建中可用，使用临时工作区与内存钥匙串，不连接本机 MCP 服务。正式版程序使用系统钥匙串和实际工作区。测试身份不得绑定已有业务工作区。

## 生产兼容与回退

- 生产登录页供各版本共用。0.3.1 支持没有邮箱和姓名的账号。已有 Google 用户增加密码时，必须保留原 Logto 用户和 Google 连接。
- 回退时先暂停新账号开通。已有密码用户须先获得同一身份下的其他可用登录方式，才能关闭密码入口。保留用户记录与本机绑定。
