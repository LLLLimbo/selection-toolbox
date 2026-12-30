---
name: seerfar-ozon-product-selection
description: 每日 Ozon 选品：读取 Ozon 选品客户端的设置、排除名单与反馈，在 Seerfar 上按类目→商品→关键词三层筛选出标杆产品，刷新观察池，并通过任务指定的专属 MCP 连接写回当日推荐。用于选品客户端当前助手的「Ozon 每日选品」任务。
---

# 每日 Ozon 选品（v2.4）

本 Skill 由选定的桌面助手每天在本机运行一次。它从 Ozon 选品客户端读取运行上下文，在 Seerfar 上完成三层筛选，然后把结构化结果写回客户端。客户端负责展示、决策和存储，本 Skill 不生成 HTML 或其他文件。

开始前先读两份参考文件：

- `references/selection-strategy.md`：选品的判断逻辑，包括时间判断、三层漏斗的门槛、评分与分级、属性检查、用反馈校准。做任何取舍都以它为准。
- `references/mcp-contract.md`：每个工具的入参和返回结构。写入前按它核对字段。

## 运行规则

- **只用任务指定的连接。** 每轮限用一个完整的 `ozon-selection-<连接 ID>`。连接名缺失、无法限定权限或核对失败时直接结束。禁止试探、改用其他连接或读取本机配置、数据库和钥匙串。
- **核对 Seerfar 账号。** 本轮使用独立浏览器会话。先通过指定连接取得锁和凭据，再核对登录身份。若已有其他账号登录、无法确认身份或无法隔离浏览器会话，停止读取页面和写回业务数据。不得复用其他轮次的登录态、记忆或报告。
- **连接失效立即结束。** 这条规则优先于重试、上报状态和释放锁。收到 `AUTH_REQUIRED`、`UNAUTHORIZED` 或 `ASSISTANT_INACTIVE` 后不再调用任何工具。
- **不要向人提问。** 定时任务运行时没有人值守。遇到需要判断的情况，按本文件和策略文档的规则取最合理的做法，`notes` 只记录可核实的结果和缺额原因。
- **只读页面，不重放接口。** 只通过页面操作和读取页面已显示的内容获取 Seerfar 数据。不要从页面请求里复制鉴权信息去自己请求接口。
- **凭据仅用于登录和核对身份。** `get_credential` 返回的账号和密码只能用于 Seerfar 登录及身份核对。任何输出、选品备注、任务状态、报告和写回参数都不得包含登录名、密码或会话令牌。
- **锁必须释放。** 拿到 Seerfar 会话锁后，无论成功还是失败，结束前都要调用 `release_session_lock`。
- **结束时上报状态。** 取得本轮配置后，最后调用一次 `report_run_status`，携带 `attempt_id` 和 `run_date`。

## 第 0 步：连接客户端，读取上下文

1. 只在指定连接调用 `ping()`，失败立即结束，不重试、不登录、不上报失败。
2. 调用 `get_run_context({"purpose":"daily","candidates":[]})`。必须取得 `dedup_version: 1`、`attempt_id`、`daily_plan` 和 `effective_scoring_weights`。若旧服务缺少能力或拒绝这些参数，停止本次任务，提示同步升级客户端、MCP 侧车和内置技能。不要登录、写入或改动原日报。
3. 本轮只使用首次返回的 `run_date`、`settings`、`effective_scoring_weights`、`economics`、`calibration` 和 `feedback`。`settings.category_scope_enabled` 开启且 `target_categories` 非空时按指定类目选品。沿用 `custom_preferences` 中的硬性排除和排序偏好。用户修改数量、类目、评分或去重参数后，下次新开一轮生效。
4. `N = daily_plan.requested` 为本轮完整目标。只补 `daily_plan.remaining` 款。各限定类目仅补 `remaining_by_category` 的缺额，合计不得超过 `remaining`。`selected_keys` 中的商品当天已入选，即使已处理也不释放名额。保留其他类目和超出新目标的已有结果。
5. `watchlist` 只用于刷新，`exclude_keywords`、`already_selling` 用于核对关键词及在售风险。商品状态以批量预检和保存回执为准。`insight_due` 决定是否需要本期市场洞察。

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
3. 全部查完后，一次性调用 `save_snapshots`。只提交仍在观察的 SKU。

观察池商品不占新推荐名额，也不要放进 `save_recommendations` 的 `items`。**观察池刷新不受 `target_categories` 白名单限制**，仍全部照常刷新。`remaining = 0` 时跳过第 4 至 7 步，按需准备洞察，再用空 `items` 确认本轮新增为 0。

## 第 4 步：三层漏斗

只搜索有余量且未列入 `blocked_category_ids` 的范围。以缺额的两倍为候选目标，候选不足时按策略 3.4 放宽允许调整的指标，仍不足时按实际数量交付。

限定类目时，在 Seerfar 的 Category & Subcategory 中按 `name_zh` 或 `name_en` 准确勾选目标一级或二级类目，确认未勾选 Exclude selected。每个类目独立准备候补，不跨类抓取或借用名额。对所有候选应用用户的价格、重量、敏感属性和选品偏好。

**类目层（Categories Research，/admin/category-search）**：平台选 Ozon，切到 Advanced，Period 选 Last 30 days。起始条件：营收增速 ≥ 20%、均价 500–5,000 ₽、平均评论数 ≤ 3,000、平均重量 ≤ 1,000 g、跨境占比 ≥ 10%。用 JS 读取 `tbody tr`。要选的是跨境占比高、销量环比高、季节性和时间判断相符、退货取消率低的类目。

**商品层（Product Research，/admin/product-search）**：切到 Advanced。条件：Seller type = Cross-border sellers、Launch Age = Last 180 days、评论数 ≤ 300、重量 ≤ 1,000 g、价格 700–5,000 ₽、月销 ≥ 300、销量增速 ≥ 20%。每页改成 100 行，至少看前 300 个。

- 每页加载完后，粘贴执行 `scripts/seerfar_product_table.js`，再调用 `JSON.stringify(window.__rows())`，读取结构化行，包括 SKU、标题、图片地址和 Ozon 链接。图片地址是推荐卡片的实图来源，**每个候选都必须有**；表格里没有时，打开 Ozon 商品页取主图。
- 找「簇」：同一细分里有多个跨境新链接，在评论数很少时就做到月销数百到上千。这是最强的信号。

**先批量预检。** 按 `ozon:<SKU>` 去除本批重复和当天已选，保留 SKU 字符串。每批调用 `get_run_context({"purpose":"daily","attempt_id":"本轮 ID","candidates":[…]})`。每个候选提交 `product_key`、`sku`、`sales_30d` 和实际 `category_id`，有核心词时带 `core_keyword_ru`。无标准 ID 时传页面显示的完整 `category` 路径，用回执里的标准 ID。优先二级类目，禁止凭标题、上级类目或名额猜子类。只有 `eligible = true` 的商品才继续。没有候选时切勿用无轮次的空数组重开任务。

**关键词层（Market Research，/admin/market）**：每个候选细分取一个核心俄语关键词，匹配模式用 Exact，一次只查一个词。读取月搜索、搜索增速、出单商品数、Market Space、Conversion Concentration、退货/取消率和平均价，并记下增长最快的 2–3 个长尾词。查不到数据就换同义词，仍然没有就放弃这个候选。

## 第 5 步　复核商品资格

取得核心俄语词后带 `core_keyword_ru` 在同一轮批量复核，按输入序号和商品键核对 `item_results`。预检不占名额。任何一次预检失败、缺失结果或类目不明，都不能把该商品当成合格。不要逐件调用历史工具。

- 只保留 `new`、`window_elapsed`、`sales_growth` 且通过所有常规条件的候选。未处理商品默认 30 个自然日去重，窗口内仅当实际月销比上次入选时增长至少 50% 才能提前复推。取本轮 `recommendation_cooldown_days` 和 `recommendation_growth_pct`。无有效基数不能提前复推。不要用环比、观察快照或决定时销量代替。
- 不感兴趣永久排除，只有用户恢复或撤销后才可重新判断。观察、候选、调研、开发池商品和有效侵权关键词命中项不得参选。不要写入 `resurfaced_reason`。
- 与 `already_selling` 完全相同的 Ozon SKU 跳过。不同 SKU 与在售品同细分、同功能时，在 `risks` 标明已有在售品名称，先例验证以外的维度不加分。同一细分只留一个标杆，其余作为 `precedents`。

## 第 6 步：测算与评分

1. **物流与采购价上限**：用 `economics` 和 `calibration` 算出每个候选的物流档位、物流费和采购价上限，公式见策略文档 4.1。某类目在 `calibration` 里的订单数 ≥ 30 时，用它的实际广告占比和佣金替换默认值，并在 `est.assumptions_note` 写明。
2. **分项与反馈**：按策略第四节给七个维度打 1–5 分。使用本轮 `effective_scoring_weights`，其中默认模式已完成权重校准，自定义模式固定为保存的比例。按第十二节处理其余反馈，将实际生效的调整写进商品的 `feedback_adjustments`。不要重复调整权重。
3. **一票否决**：按第四节检查所有否决条件，包括权重为 0 的维度。被否决的热门品写进 `rejected_hot`。
4. **评分与分档**：按第四节用校准后的七项分数和本轮实际权重计算 `total_score`，再分档。按未舍入的总分判断 3.5 分界线及同档顺序。

## 第 7 步　按缺额排序并保留候补

新品、窗口到期商品和增长达标的复推商品共用同一排名和名额。复推不加分、不留专属席位。按「主推 → 提前布局 → 次推 → 观察」分档，同档按未舍入总分降序。

全类目按 `remaining` 取前几名。限定模式先在每个类目内按余量截取，再合并排序并受总余量限制。每个 SKU 最多占一条规则。保留其他合格候选，按原排名分组备用。不得为凑数放宽硬性条件。

每个推荐项都必须有：至少 1 张图片、中文标题、2–3 个简短卖点胶囊 `tags`（如 `常青礼品`、`轻小 350 g`）与 1–2 个风险标签 `warn_tags`（如 `退货 16.6%`、`含锂电池`）、3–4 条带数字的 `reasons`、至少 1 条 `risks`、Exact 模式查得的核心关键词 6 项完整数据、带中文翻译 `zh` 的 `long_tail` 列表、七项评分、`est` 四档物流测算（含 `Extra Small / Budget / Small / Big`）。字段格式见 `references/mcp-contract.md`。

## 第 8 步：市场洞察（仅 `insight_due` 为 true 时）

按策略文档第十节准备 `insight`：Seerfar 站内数据和网络检索要分开标注，外部信息必须有链接和日期，政策只写到实际进展的阶段，汇率须写明当前值与年内均值对比，并附带 `platform_background`（3 条 Ozon 平台宏观背景事实）。`directions` 里引用的商品必须是本次 `items` 里的 `product_key`。仅在最终补选完成后引用已经确认写入的商品，无可引用商品时保持方向列表为空。限定类目模式下，宏观 KPI/政策/汇率保持 Ozon 全局视角，`growth` 和 `directions` 侧重已限定的类目方向。

## 第 9 步：写回并收尾

1. 调用 `save_recommendations`。传 `attempt_id`、本批唯一 `batch_id`、`run_date`、`skill_version: "2.4"`、`requested: N`、`items`、`rejected_hot`、`funnel` 和 `notes`。每项带预检确认的 `category_id` 和原始月销。无合格候选时用空 `items`。中途连接超时且结果未知时，授权仍有效才可原样重试一次，保持批次号与内容完全相同。`CONFLICT` 时停止写回，不覆盖新轮次。`VALIDATION` 时按提示修正并用新批次号重试一次。
2. 按回执 `item_results` 区分新增、更新、跳过。以最新 `daily_plan` 为准。第 2 名被淘汰时，如该类还有空位，用同类下一名补入。每轮只发送未提交过的候补，沿用 `attempt_id`、更换 `batch_id`。没有新合格候选、达到上限、余量为零或任务中断时停止。禁止按 `saved_count` 估算余量或无限重试。
3. 如需提交本期 `insight` 或更新合计结果，使用同轮新批次号和空 `items`，只提交最终的事实、缺额和已入选的引用。`funnel` 为整轮统计。禁止在报告里记录登录、工具调用过程或内部推理。
4. 调用 `release_session_lock({system: "seerfar", holder})`。调用 `report_run_status` 上报本轮状态。完整交付报 `ok`，限定类目仅因合格候选不足仍报 `ok`。全类目缺额、类目归属待确认、每日上限导致缺额、观察刷新失败或中断后已保存部分结果时，报 `partial` 并简述原因。未能保存时报 `failed`。连接失效时优先遵守停止规则。

## 常见问题

- **页面数据加载慢**：点击后要等加载完成。读到空表时等几秒再读。翻页时优先使用右下角的 Go to 输入页码，「下一页」箭头容易误点到最后一页。
- **新窗口被拦截**：Seerfar 有些按钮用 `window.open` 打开新窗口，浏览器可能会拦截。先在页面里临时替换 `window.open`，记下目标地址，再直接导航过去。
- **会话被挤下线**：Seerfar 同一账号只能在一处登录。如果中途被挤下线，最多重新登录一次。再次被挤下线时停止登录，按第 9 步保存已完成的部分并报 `partial`，未能写入时报 `failed`。两种选品模式都须说明会话中断、实际完成数和原目标数。不要把运行中断归为合格候选不足，不推测其他登录来源。
- **登录框里出现别的账号**：只使用 `get_credential` 返回的账号，不要使用页面上出现的其他账号。
- **关键词层没有的字段**：Market Research 只有平均价，没有中位价、最高价、最低价和毛利率。毛利率只在商品层按 SKU 估算，而且区分度低，只作参考，不参与评分。不要编造这些字段。
- **核对说法**：写入前，检查「最高、最低、至少 N 个」这类说法是否和原始数据一致。数字一律是近 30 天的数据，单位为 ₽。
