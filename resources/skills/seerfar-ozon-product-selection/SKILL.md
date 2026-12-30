---
name: seerfar-ozon-product-selection
description: 每日 Ozon 选品：读取 Ozon 选品客户端的设置、排除名单与反馈，在 Seerfar 上按类目→商品→关键词三层筛选出标杆产品，刷新观察池，并通过任务指定的专属 MCP 连接 写回当日推荐。用于选品客户端当前助手的「Ozon 每日选品」任务。
---

# 每日 Ozon 选品（v2.3）

本 Skill 由选定的桌面助手每天在本机运行一次。它从 Ozon 选品客户端读取运行上下文，在 Seerfar 上完成三层筛选，然后把结构化结果写回客户端。客户端负责展示、决策和存储，本 Skill 不生成 HTML 或其他文件。

开始前先读两份参考文件：

- `references/selection-strategy.md`：选品的判断逻辑，包括时间判断、三层漏斗的门槛、评分与分级、属性检查、用反馈校准。做任何取舍都以它为准。
- `references/mcp-contract.md`：每个工具的入参和返回结构。写入前按它核对字段。

## 运行规则

- **只用任务指定的连接。** 每轮限用一个完整的 `ozon-selection-<连接 ID>`。连接名缺失、无法限定权限或核对失败时直接结束。禁止试探、改用其他连接或读取本机配置、数据库和钥匙串。
- **核对 Seerfar 账号。** 本轮使用独立浏览器会话。先通过指定连接取得锁和凭据，再核对登录身份。若已有其他账号登录、无法确认身份或无法隔离浏览器会话，停止读取页面和写回业务数据。不得复用其他轮次的登录态、记忆或报告。
- **连接失效立即结束。** 这条规则优先于重试、上报状态和释放锁。收到 `AUTH_REQUIRED`、`UNAUTHORIZED` 或 `ASSISTANT_INACTIVE` 后不再调用任何工具。
- **不要向人提问。** 定时任务运行时没有人值守。遇到需要判断的情况，按本文件和策略文档的规则取最合理的做法，并把判断写进 `save_recommendations` 的 `notes`。
- **只读页面，不重放接口。** 只通过页面操作和读取页面已显示的内容获取 Seerfar 数据。不要从页面请求里复制鉴权信息去自己请求接口。
- **凭据仅用于登录和核对身份。** `get_credential` 返回的账号和密码只能用于 Seerfar 登录及身份核对。任何输出、选品备注、任务状态、报告和写回参数都不得包含登录名、密码或会话令牌。
- **锁必须释放。** 拿到 Seerfar 会话锁后，无论成功还是失败，结束前都要调用 `release_session_lock`。
- **结束时上报状态。** 最后调用一次 `report_run_status`。

## 第 0 步：连接客户端，读取上下文

1. 只在指定连接调用 `ping()`，失败立即结束，不重试、不登录、不上报失败。
2. 调用 `get_run_context({purpose: "daily"})` 与 `get_selection_preferences()`，记下：
   - **本轮评分配置**取自 `get_run_context` 首次返回的 `settings.scoring` 和 `effective_scoring_weights`。本轮所有类目沿用这一份，运行中设置变化留到下轮。旧客户端缺少字段时按策略第四节处理。
   - **选品偏好**（来自 `get_selection_preferences()`）：
     - `category_scope_enabled` 与 `target_categories`：若 `category_scope_enabled` 为 `true` 且 `target_categories` 非空，进入**限定类目模式（白名单）**，今天要写入的新推荐总目标 `N = Σ quota`（逐类目按各自 `quota` 选品）；否则走全类目模式，`N = settings.rec_count`；
     - `custom_preferences`：用户填写的其他选品偏好（价格带、重量上限、规避方向、季节/常青要求、竞争度偏好等），非空时须贯穿后续三层漏斗、评分与排序，并在 `notes` 中简要说明执行情况；
   - `exclude`、`exclude_keywords`、`already_selling`：去重依据；
   - `watchlist`：需要刷新数据的观察池商品；
   - `economics` 和 `calibration`：计算物流档位和采购价上限用；
   - `feedback`：校准评分用（策略文档第十二节）；
   - `insight_due`：今天是否需要附带市场洞察。

## 第 1 步：登录 Seerfar

1. 每轮生成唯一标识 `holder = "daily-" + run_date + "-" + 随机 UUID`，本轮续期和释放都使用它。调用 `acquire_session_lock({system: "seerfar", holder, ttl_seconds: 5400})`。如果返回 `LOCK_HELD`，等 2 分钟再试，最多试 5 次。仍然拿不到时，调用 `report_run_status` 上报 `failed`（原因写「Seerfar 会话锁被占用」），然后结束。
2. 调用 `get_credential({system: "seerfar"})`，在浏览器打开 https://www.seerfar.cn/admin/ 并登录。
3. 登录页出现验证码、短信验证或账号异常提示时，不要尝试绕过。释放锁，上报 `failed`，原因写清页面上看到的提示，然后结束。
4. 运行超过 60 分钟时，用同一个 `holder` 再调用一次 `acquire_session_lock` 续期。

## 第 2 步：时间判断

按策略文档第二节计算「最早起量日」（今天 + 约 6 周），排除起量日前就会结束的节日和季节品，确定本轮优先的季节方向。结论用一句话写进 `notes`。

## 第 3 步：刷新观察池

对 `watchlist` 里的每个商品：

1. 在 Product Research 的搜索框里输入 SKU 查询，读取价格、月销、销量增速、营收、评分、评论数、Gross Margin 和商品图片。
2. Seerfar 查不到时，打开 `https://www.ozon.ru/product/<SKU>/`，读取价格、评分、评论数和主图，月销填 `null`。
3. 全部查完后，一次性调用 `save_snapshots`。

观察池商品不占新推荐名额，也不要放进 `save_recommendations` 的 `items`。**观察池刷新不受 `target_categories` 白名单限制**，仍全部照常刷新。

## 第 4 步：三层漏斗

**目标：至少收集 2×N 个候选，再从中选出 N 个。** 候选不足时逐步放宽条件（顺序见策略文档 3.4），每放宽一次都写进 `notes`。

> **选品偏好（来自 `get_selection_preferences()`）：**
> - **限定类目模式（当 `category_scope_enabled` 为 `true` 且 `target_categories` 非空时）**：仅在 `target_categories` 指定的 Ozon 类目范围内执行三层漏斗，**严禁跨类目抓取或凑数**。在 Seerfar 的 **Category & Subcategory（类目及子类目）** 级联选择器中，按每条规则的 `name_en`（英文界面）或 `name_zh`（简体中文界面）逐类目或分批勾选对应的一级/二级类目（在 `/admin/product-search` 务必确认 `Exclude selected / 排除所选项` 未勾选）。每个类目以 `2 × quota` 为候选目标；候选不足时按策略文档 3.4 逐步放宽指标门槛，但**仍不足 `quota` 时有多少选多少，不强求、不跨类补齐**。
> - **其他选品偏好（当 `custom_preferences` 非空时）**：将其中的硬性排除（如规避品类/敏感属性）作为前置过滤，将其中的价格带、重量档、常青/蓝海等倾向作为 Seerfar 筛选条件及同分排序优先级，并在 `notes` 中用一句话记录本轮如何落实用户偏好。

**类目层（Categories Research，/admin/category-search）**：平台选 Ozon，切到 Advanced，Period 选 Last 30 days。起始条件：营收增速 ≥ 20%、均价 500–5,000 ₽、平均评论数 ≤ 3,000、平均重量 ≤ 1,000 g、跨境占比 ≥ 10%。用 JS 读取 `tbody tr`。要选的是跨境占比高、销量环比高、季节性和时间判断相符、退货取消率低的类目。

**商品层（Product Research，/admin/product-search）**：切到 Advanced。条件：Seller type = Cross-border sellers、Launch Age = Last 180 days、评论数 ≤ 300、重量 ≤ 1,000 g、价格 700–5,000 ₽、月销 ≥ 300、销量增速 ≥ 20%。每页改成 100 行，至少看前 300 个。

- 每页加载完后，粘贴执行 `scripts/seerfar_product_table.js`，再调用 `JSON.stringify(window.__rows())`，读取结构化行，包括 SKU、标题、图片地址和 Ozon 链接。图片地址是推荐卡片的实图来源，**每个候选都必须有**；表格里没有时，打开 Ozon 商品页取主图。
- 找「簇」：同一细分里有多个跨境新链接，在评论数很少时就做到月销数百到上千。这是最强的信号。

**关键词层（Market Research，/admin/market）**：每个候选细分取一个核心俄语关键词，匹配模式用 Exact，一次只查一个词。读取月搜索、搜索增速、出单商品数、Market Space、Conversion Concentration、退货/取消率和平均价，并记下增长最快的 2–3 个长尾词。查不到数据就换同义词，仍然没有就放弃这个候选。

## 第 5 步：去重

逐个检查候选，按以下规则处理：

| 情况 | 处理 |
| --- | --- |
| `product_key` 在 `exclude` 中，原因为 `candidate`、`developed` 或 `in_research` | 去掉 |
| 原因为 `passed`，且距离决策日期不满 `pass_cooldown_days` | 去掉；**例外**：当前月销比 `sales_30d_at_decision` 高出 `resurface_sales_growth_pct` 以上时保留，并在 `resurfaced_reason` 写明前后月销 |
| 核心词命中 `exclude_keywords` 且仍在有效期内 | 去掉 |
| 与 `already_selling` 中的商品同细分、同功能 | 保留，但在 `risks` 写「店铺已有同类在售：<名称>」，评分中「先例验证」以外的维度不加分 |
| 同一细分有多个候选 | 只保留一个标杆，其余作为 `precedents` |

## 第 6 步：测算与评分

1. **物流与采购价上限**：用 `economics` 和 `calibration` 算出每个候选的物流档位、物流费和采购价上限，公式见策略文档 4.1。某类目在 `calibration` 里的订单数 ≥ 30 时，用它的实际广告占比和佣金替换默认值，并在 `est.assumptions_note` 写明。
2. **分项与反馈**：按策略第四节给七个维度打 1–5 分。使用本轮 `effective_scoring_weights`，其中默认模式已完成权重校准，自定义模式固定为保存的比例。按第十二节处理其余反馈，将实际生效的调整写进商品的 `feedback_adjustments`。不要重复调整权重。
3. **一票否决**：按第四节检查所有否决条件，包括权重为 0 的维度。被否决的热门品写进 `rejected_hot`。
4. **评分与分档**：按第四节用校准后的七项分数和本轮实际权重计算 `total_score`，再分档。按未舍入的总分判断 3.5 分界线及同档顺序。

## 第 7 步：排序并选出 N 个

按「主推 → 提前布局 → 次推 → 观察」排序，同一档内按总分从高到低。
- **全类目模式**：取前 N 个。如果合格候选少于 N，就有多少写多少，不要用不合格的商品凑数，并在 `notes` 写明缺口和原因。
- **限定类目模式**：按每个目标类目分别排序并取前 `quota` 个，再合并进 `items`；单类目合格候选少于 `quota` 时直接按实际数量写入，不跨类借用名额，在 `notes` 中简短记录各类目产出（如 `限定类目：家用照明 3/3 款，汽车电子产品 2/2 款`）。

每个推荐项都必须有：至少 1 张图片、中文标题、2–3 个简短卖点胶囊 `tags`（如 `常青礼品`、`轻小 350 g`）与 1–2 个风险标签 `warn_tags`（如 `退货 16.6%`、`含锂电池`）、3–4 条带数字的 `reasons`、至少 1 条 `risks`、Exact 模式查得的核心关键词 6 项完整数据、带中文翻译 `zh` 的 `long_tail` 列表、七项评分、`est` 四档物流测算（含 `Extra Small / Budget / Small / Big`）。字段格式见 `references/mcp-contract.md`。

## 第 8 步：市场洞察（仅 `insight_due` 为 true 时）

按策略文档第十节准备 `insight`：Seerfar 站内数据和网络检索要分开标注，外部信息必须有链接和日期，政策只写到实际进展的阶段，汇率须写明当前值与年内均值对比，并附带 `platform_background`（3 条 Ozon 平台宏观背景事实）。`directions` 里引用的商品必须是本次 `items` 里的 `product_key`。限定类目模式下，宏观 KPI/政策/汇率保持 Ozon 全局视角，`growth` 和 `directions` 侧重已限定的类目方向。

## 第 9 步：写回并收尾

1. 调用 `save_recommendations`，参数包括 `run_date`、`skill_version: "2.3"`、`requested: N`、`items`、`rejected_hot`、`funnel`、`notes`，需要时加上 `insight`。在 `notes` 中简述本轮实际采用的选品范围、目标和入选数量。若有保留的类目清单但限制已关闭，明确写“类目限制已关闭，本轮按全类目选品”。返回 `VALIDATION` 时按提示修正，再重试一次。
2. 调用 `release_session_lock({system: "seerfar", holder})`。
3. 调用 `report_run_status`：全部完成报 `ok`；**限定类目模式下，若仅为某类目合格候选少于其 `quota`（且无观察池刷新失败或运行中断），仍正常报 `ok`**；全类目模式下推荐数少于 N，或观察池有商品没能刷新，报 `partial` 并写明原因；没能写入推荐时报 `failed`。

## 常见问题

- **页面数据加载慢**：点击后要等加载完成。读到空表时等几秒再读。翻页时优先使用右下角的 Go to 输入页码，「下一页」箭头容易误点到最后一页。
- **新窗口被拦截**：Seerfar 有些按钮用 `window.open` 打开新窗口，浏览器可能会拦截。先在页面里临时替换 `window.open`，记下目标地址，再直接导航过去。
- **会话被挤下线**：Seerfar 同一账号只能在一处登录。如果中途被挤下线，最多重新登录一次。再次被挤下线时停止登录，按第 9 步保存已完成的部分并报 `partial`，未能写入时报 `failed`。两种选品模式都须说明会话中断、实际完成数和原目标数。不要把运行中断归为合格候选不足，不推测其他登录来源。
- **登录框里出现别的账号**：只使用 `get_credential` 返回的账号，不要使用页面上出现的其他账号。
- **关键词层没有的字段**：Market Research 只有平均价，没有中位价、最高价、最低价和毛利率。毛利率只在商品层按 SKU 估算，而且区分度低，只作参考，不参与评分。不要编造这些字段。
- **核对说法**：写入前，检查「最高、最低、至少 N 个」这类说法是否和原始数据一致。数字一律是近 30 天的数据，单位为 ₽。
