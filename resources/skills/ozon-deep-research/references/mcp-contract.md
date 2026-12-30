# MCP 接口约定（ozon-selection）

版本 2.4（2026-12-30）

每个工具箱账号为每个助手单独授权一个 `ozon-selection-<连接 ID>`。只在任务指定的完整连接名下使用以下 16 个工具。首个调用必须是 `ping()`。连接名缺失或无法限定权限时停止。禁止枚举、试用或切换其他连接，禁止直接读写本地数据库、配置和钥匙串。

退出、切换账号、会话过期和恢复备份都会撤销本轮授权。即使重新登录原账号，也须重新建立助手连接再开始新一轮任务。旧版通用连接不能访问工作区。工具参数不能指定账号或工作区。Seerfar 登录只使用本连接的凭据，浏览器会话必须独立且账号可核对。

## 通用约定

- `product_key` = `"ozon:" + Ozon SKU`，例如 `ozon:1782345678`。
- 金额：字段名以 `_rub` 结尾为卢布，以 `_cny` 结尾为人民币；百分比字段以 `_pct` 结尾，填数字（`17.5` 表示 17.5%）。
- 时间用 ISO 8601，日期用 `YYYY-MM-DD`，按 `get_run_context` 返回的 `timezone` 计算。
- 拿不到的字段填 `null`，不要编造，也不要用 0 代替未知。
- 出错时返回 `{"error": {"code": "...", "message": "..."}}`。常见错误码：

| 错误码 | 含义 | Skill 应该怎么做 |
| --- | --- | --- |
| `AUTH_REQUIRED` | 工作区未解锁、连接归属不符或会话已失效 | 立即结束本轮，不重试、不代登录、不再调用其他工具或上报失败 |
| `UNAUTHORIZED` | 连接凭据无效 | 立即结束，禁止重放请求或改用其他连接 |
| `ASSISTANT_INACTIVE` | 此助手未被选为当前执行助手 | 直接结束，不重试、不登录、不上报失败 |
| `LOCK_HELD` | Seerfar 会话锁被别的任务占用 | 按各 Skill 的规定等待或结束 |
| `LEASE_LOST` | 任务租约已过期并被重新分配，令牌失效 | 立即停止，不再提交，不再心跳 |
| `TASK_CANCELED` | 用户取消了任务 | 立即停止 |
| `VALIDATION` | 入参不符合结构，`message` 说明哪个字段 | 修正后重试一次 |
| `NOT_FOUND` | 对象不存在 | 记录并跳过 |

## 1. 通用工具

### `ping()`
返回 `{ok, client_version, db}`。每次运行的第一步调用；失败时直接结束。

### `get_run_context({purpose, candidates?, attempt_id?})`

`purpose` 取 `"daily"` 或 `"research"`。省略 `candidates` 和 `attempt_id` 时兼容旧调用。调研只使用旧调用。每日选品采用以下两种调用。

- 传 `{"purpose":"daily","candidates":[]}` 开启一轮。返回 `dedup_version: 1`、`attempt_id`、`daily_plan`、空 `item_results` 及下方运行配置。新版只返回生效的目标规则，`exclude` 为空，逐项状态由批量预检提供。选品日、设置、权重和经济参数固定至本轮结束。新任务重新读取。缺少上述能力时停止写回并提示升级。
- 同一轮传 `attempt_id` 和 `candidates` 数组进行预检。可携带空数组只刷新计划。每项提供 `product_key`、字符串 `sku`、原始 `sales_30d`、标准 `category_id` 及可用的 `core_keyword_ru`。缺少标准 ID 时可传 `category` 完整路径，使用返回的标准 ID。预检结果只含能力标记、轮次、最新计划和逐项判断，不创建日报。重启或切换工作区后重新开始。

`daily_plan` 包含 `run_date`、完整目标 `requested`、全天累计 `day_total`、`selected_keys`、当前范围 `scope_selected`、可新增数 `remaining`。`selected_by_category` 和 `remaining_by_category` 按标准类目 ID 记录数量。`blocked_category_ids` 中的类目因旧商品归属不明暂停补选。`limited_by_daily_cap` 是受当日 100 款上限限制的缺额。各类目独立计算，实际新增不可超过 `remaining`。

预检请求示例

```json
{"purpose":"daily","attempt_id":"<本轮 ID>","candidates":[{"product_key":"ozon:123","sku":"123","sales_30d":1500,"category_id":"pet-products","core_keyword_ru":"игрушка для кошки"}]}
```

`item_results` 每项包含从 0 开始的 `index`、`product_key`、`eligible`、`reason`、`category_id`、`target_rule_id`、`previous_run_date`、`previous_sales_30d` 和 `previous_from_snapshot`。历史快照只能代表该日留存值。只有 `new`、`window_elapsed`、`sales_growth` 可参选。其余原因包括 `already_selected`、`invalid_sku`、`duplicate_in_batch`、`passed`、`watch`、`candidate`、`in_research`、`developed`、`already_selling`、`keyword_excluded`、`recent`、`missing_sales`、`unknown_category`、`outside_scope`、`unverified_quota`、`category_full`、`target_full`、`daily_limit`。预检不预留名额。

`already_selling` 按店小秘同步的 Ozon 平台 SKU 精确匹配，商家货号和相似商品名不参与判定。核心俄语词为空时，用该 SKU 截至选品日最近一次留存的核心词核对有效屏蔽项。

旧调用返回的运行配置示例

```json
{
  "run_date": "2026-12-15",
  "timezone": "Asia/Shanghai",
  "settings": {
    "rec_count": 30,
    "scoring": {
      "mode": "default",
      "weights": {"demand": 15, "trend": 15, "comp": 20, "proof": 20, "after": 15, "window": 10, "ship": 5}
    },
    "recommendation_cooldown_days": 30,
    "recommendation_growth_pct": 50,
    "pass_cooldown_days": 90,
    "resurface_sales_growth_pct": 50,
    "watch_remind_days": 14,
    "insight_interval_days": 7,
    "max_running": 1,
    "category_scope_enabled": false,
    "target_categories": [
      {
        "id": "construction-and-renovation/household-lighting",
        "name_zh": "家用照明",
        "path_zh": "建筑和装修 / 家用照明",
        "name_en": "Household Lighting",
        "name_ru": "Строительство и ремонт",
        "quota": 8
      }
    ],
    "custom_preferences": "优先轻小件（单件打包重量 ≤ 500 g，尽量落入 Extra Small 物流档以降低头程运费）。"
  },
  "exclude": [
    {"product_key": "ozon:123", "reason": "passed", "reason_code": "low_margin",
     "decided_at": "2026-11-02", "sales_30d_at_decision": 820}
  ],
  "exclude_keywords": [{"ru": "...", "reason": "ip_risk", "until": "2027-02-01"}],
  "watchlist": [
    {"product_key": "ozon:456", "sku": "456", "title_ru": "...", "added_at": "2026-12-10",
     "last_snapshot": {"date": "2026-12-14", "price_rub": 1290, "sales_30d": 1480,
                       "rating": 4.8, "reviews": 211, "sellers": null}}
  ],
  "already_selling": [{"ozon_product_id": "...", "sku": "...", "name": "...", "category": "..."}],
  "economics": {
    "fx_rub_per_cny": 12.44,
    "commission_table": [{"category_match": "*", "price_max_rub": 1500, "pct": 12}],
    "logistics_groups": [
      {"name": "Extra Small", "max_weight_g": 500, "max_price_rub": 1500, "base_cny": 3.37, "per_g_cny": 0.0281},
      {"name": "Budget", "max_weight_g": 2000, "max_price_rub": 1500, "base_cny": 25.83, "per_g_cny": 0.0191},
      {"name": "Small", "max_weight_g": 2000, "max_price_rub": 7000, "base_cny": 17.97, "per_g_cny": 0.0281},
      {"name": "Big", "max_weight_g": 25000, "max_price_rub": null, "base_cny": 40.44, "per_g_cny": 0.0191}
    ],
    "platform_logistics_fee": {"pct": 2, "min_rub": 15, "max_rub": 200},
    "ads_pct": 8, "payout_fx_pct": 2, "target_margin_pct": 15, "return_loss_factor": 0.1,
    "updated_at": "2026-12-09"
  },
  "calibration": {
    "by_category": [{"category": "...", "ads_pct": 6.1, "commission_pct": 14.2,
                     "logistics_vs_table_pct": 108, "orders": 412}],
    "updated_at": "2026-12-14"
  },
  "feedback": {
    "by_tier": [{"tier": "main", "developed": 9, "hit": 5, "hit_rate_pct": 56}],
    "by_category": [{"category": "...", "developed": 6, "hit_rate_pct": 17,
                     "margin_gap_pct": -6.5, "first_order_days_median": 19}],
    "by_price_band": [{"from_rub": 1000, "to_rub": 1500, "developed": 7, "hit_rate_pct": 43}],
    "pass_reasons_30d": [{"code": "low_margin", "n": 14}, {"code": "competition", "n": 6}],
    "notes": ["…客户端生成的一句话说明…"]
  },
  "effective_scoring_weights": {"demand": 15, "trend": 15, "comp": 20, "proof": 20, "after": 15, "window": 10, "ship": 5},
  "insight_due": true
}
```

- `settings.category_scope_enabled`、`settings.target_categories` 与 `settings.custom_preferences`：与 `get_selection_preferences()` 返回的「选品偏好」保持一致，便于向后兼容。当 `category_scope_enabled` 为 `true` 且 `target_categories` 非空时，进入「限定类目选品（白名单）」模式，每个条目指定一个 Ozon 官方一级或二级类目（含 `name_zh`、`path_zh`、`name_en`、`name_ru`）及该类目独立配额 `quota`；此时当日总目标 `requested = Σ quota`（替代全局 `rec_count`）。`custom_preferences` 为用户填写的其他选品偏好文本。
- `settings.scoring` 与 `get_selection_preferences().scoring` 均提供模式和基础比例。每日选品以任务启动时取得的配置为准。旧版缺少该字段时沿用默认模式。
- `effective_scoring_weights` 是本轮评分使用的七项整数百分比。默认模式已计入本轮反馈校准，自定义模式等于 `settings.scoring.weights`。本轮所有类目使用同一份结果，禁止重复校准权重。新版每日任务缺少实际权重时停止写回。
- `recommendation_cooldown_days` 为 1 至 365 个自然日，默认 30。未处理商品距最近一次推荐达到该天数后可重新参选。窗口内仅当原始月销较上次入选时增长至少 `recommendation_growth_pct`（整数 1 至 500，默认 50）时提前参选，基数缺失、非正或当前销量缺失时不适用。首次推荐无需历史销量。
- 不感兴趣永久排除，只有手动恢复或撤销可解除。`pass_cooldown_days` 仅用于侵权关键词，`resurface_sales_growth_pct` 仅为旧版本保留。任何增长均不得覆盖有效决定。
- `exclude.reason`：`passed`（不感兴趣）、`candidate`（候选池）、`developed`（已开发）、`in_research`（调研中）。
- `pass_reasons_30d.code`：`low_margin` 利润不够、`logistics` 物流不划算、`ip_risk` 侵权或品牌风险、`certification` 需要认证、`competition` 竞争太激烈、`season` 季节不对、`duplicate` 与货盘或在售重复、`other` 其他。
- `hit` 的定义由客户端计算：上架 60 天内月销达到选品时预测值的 70% 以上，且实际毛利率不低于预测值 5 个百分点以上。
- `insight_due`：由客户端按用户配置的 `settings.insight_interval_days`（默认 7 天）自动计算，为 `true` 时每日选品需要附带市场洞察。

### `get_selection_preferences()`
返回用户在「设置 → 常规与推荐」中配置的评分、限定类目与其他选品偏好。

```json
{
  "scoring": {
    "mode": "default",
    "weights": {"demand": 15, "trend": 15, "comp": 20, "proof": 20, "after": 15, "window": 10, "ship": 5}
  },
  "category_scope_enabled": false,
  "target_categories": [
    {
      "id": "construction-and-renovation/household-lighting",
      "name_zh": "家用照明",
      "path_zh": "建筑和装修 / 家用照明",
      "name_en": "Household Lighting",
      "name_ru": "Строительство и ремонт",
      "quota": 8
    }
  ],
  "custom_preferences": "优先轻小件（单件打包重量 ≤ 500 g，尽量落入 Extra Small 物流档以降低头程运费）。"
}
```

- `scoring.mode` 为 `default` 时按选品策略校准默认权重，为 `custom` 时固定使用保存的比例。其他反馈、独立分档与否决规则继续生效。
- `scoring.weights` 与 `scores` 使用同名的七个字段。各项均为 0–100 的整数百分比，总和为 100。校准后按 `Σ(scores[key] × weights[key]) / 100` 计算总分，先分档、排序，再按名额选取。
- `category_scope_enabled` 与 `target_categories`：为 `true` 且非空时严格仅在白名单类目内按各自 `quota` 选品。
- `custom_preferences`：用户自定义的其他选品偏好说明（为空字符串表示未设额外偏好）；非空时在三层漏斗筛选、评分与排序阶段须严格遵循。

### `acquire_session_lock({system, holder, ttl_seconds})` / `release_session_lock({system, holder})`
`system` 固定为 `"seerfar"`。返回 `{acquired, holder, until}`。同一 `holder` 再次调用即为续期。保证同一时间只有一个 Agent 登录 Seerfar，避免互相顶号。拿到锁的任务结束前**必须**释放，出错时也要释放。

### `get_credential({system})`
`system` 固定为 `"seerfar"`。返回 `{username, password}`。客户端会记录每次调用。登录名和密码仅用于 Seerfar 登录和核对身份，不得写进日志、报告、备注、任务状态或其他工具参数。

### `report_run_status({run_type, run_date, status, message, attempt_id?})`

每日任务传本轮 `attempt_id`。返回 `{"ok":true}`。已有更新轮次时返回 `CONFLICT`，旧任务和无轮次的旧调用不能覆盖新日报。新一轮未成功保存时，失败上报只记录任务状态，保留原日报。每日上限或类目归属不明导致的缺额需报 `partial`。

`run_type`：`"daily"`。`status`：`"ok"`、`"partial"`、`"failed"`。每日选品结束时调用一次；失败时 `message` 写清原因（例如「登录页出现验证码，未能登录」）。限定类目模式下，若仅因某类目合格候选少于其 `quota` 而导致总数少于 `requested`，仍正常报 `"ok"`。

## 2. 每日选品用到的工具

### `save_snapshots({run_date, items})`
观察池商品的当日数据。以 `product_key + run_date` 去重，重复调用会覆盖。已淘汰的 SKU 不再写入观察快照。

```json
{"product_key": "ozon:456", "sku": "456", "price_rub": 1290, "sales_30d": 1520,
 "sales_growth_pct": 12, "revenue_30d_rub": 1960800, "rating": 4.8, "reviews": 219,
 "sellers": null, "gross_margin_pct": 54, "image_urls": ["https://..."], "source": "seerfar"}
```

### `save_recommendations({run_date, skill_version, requested, items, rejected_hot, funnel, notes, insight, attempt_id?, batch_id?})`

- 每日任务传 `skill_version: "2.4"`、`daily_plan.run_date`、`daily_plan.requested`、`attempt_id` 和新 `batch_id`。批次号限 1 至 128 位英文字母、数字、点、下划线或短横线。网络重试使用同一批次号和相同内容，返回原回执。内容变化须更换批次号。冲突返回 `CONFLICT`。旧接口同时省略这两个 ID，仍执行去重和配额检查。
- 每项带实际 `category_id`，优先二级路径。`target_rule_id` 由服务匹配。子类可抵扣父类，每个 SKU 最多命中一条规则。保留所有同日已选项，刷新不改变名次、归属、首次入选基数或复推信息。`resurfaced_reason` 由服务计算。观察池仅走 `save_snapshots`。
- 本批按主推、提前布局、次推、观察及未舍入总分降序选择，新增名次从原最大名次顺延。新旧商品共用排名。保存前复核有效决定和余量。已处理商品继续占用原名额。无新增时允许空 `items`。空备注或缺失的漏斗、洞察、热门淘汰项保留此前数据。
- 回执含 `ok`、`run_id`、`warnings`、`saved_count`、`added_count`、`updated_count`、`item_results` 和最新 `daily_plan`。每项在预检字段上增加 `action`，取 `added`、`updated`、`skipped`。`saved_count = added_count + updated_count`，仅表示本批写入数。原有 25/30 款时更新 1 款、新增 4 款、跳过 1 款，`saved_count = 5`，全天 29 款，仍可补 1 款。按回执余量从同类候补继续补选。

推荐项 `RecItem`：

```json
{
  "product_key": "ozon:1782345678",
  "sku": "1782345678",
  "ozon_url": "https://www.ozon.ru/product/1782345678/",
  "title_ru": "...", "title_zh": "...",
  "category": "建筑和装修 / 家用照明",
  "category_id": "construction-and-renovation/household-lighting",
  "image_urls": ["https://..."],
  "price_rub": 1190, "sales_30d": 1360, "sales_growth_pct": 85, "revenue_30d_rub": 1618400,
  "rating": 4.7, "reviews": 96, "launch_date": "2026-09-20", "weight_g": 380,
  "seller_type": "cross_border", "fulfillment": "realFBS", "gross_margin_pct": 55,
  "core_keyword": {"ru": "...", "zh": "...", "monthly_searches": 94000, "search_growth_pct": 41,
                   "market_space": 112, "concentration_pct": 31, "return_rate_pct": 17,
                   "avg_price_rub": 1450},
  "long_tail": [{"ru": "...", "zh": "...", "monthly_searches": 8200, "growth_pct": 64}],
  "scores": {"demand": 4, "trend": 4, "comp": 4, "proof": 5, "after": 2, "window": 5, "ship": 4},
  "total_score": 4.0,
  "tier": "main",
  "reasons": ["…每条带数字…"],
  "risks": ["…"],
  "precedents": [{"sku": "...", "price_rub": 1090, "sales_30d": 1320, "growth_pct": 120,
                  "reviews": 58, "gross_margin_pct": 54}],
  "est": {"logistics_group": "Extra Small", "logistics_cny": 14.0,
          "purchase_ceiling_cny": 38.2, "assumptions_note": "推广 8%、换汇 2%、目标净利 15%"},
  "resurfaced_reason": null,
  "feedback_adjustments": ["…本条受哪条反馈规则影响，没有就留空数组…"],
  "tags": ["常青礼品", "轻小 380g"],
  "warn_tags": ["退货约 17%"]
}
```

- `tier`：`main` 主推、`secondary` 次推、`early` 提前布局、`watch` 观察。
- `rejected_hot`：`[{"category": "...", "evidence": "...", "reason": "..."}]`，已过滤的热门品。
- `funnel`：`{"categories": 194, "products": 1174, "reviewed": 200, "candidates": 64, "keywords_checked": 28, "selected": 30}`。
- `insight`：仅在 `insight_due` 为 `true` 时提供，结构见下。

```json
{
  "headline": "一句结论", "subline": "两三句原因",
  "kpis": [{"value": "+42%", "label": "Ozon Q3 GMV 同比", "source_url": "...", "source_date": "2026-11-..."}],
  "growth": [{"category_zh": "...", "sales_growth_pct": 180, "cross_border_pct": 46}],
  "calendar": [{"date": "2027-02-23", "event": "祖国保卫者日", "implication": "..."}],
  "top_categories": [{"category_zh": "...", "revenue_rub": 0, "growth_pct": 0,
                      "cross_border_pct": 0, "sellers": 0, "return_rate_pct": 0}],
  "environment": [{"topic": "税费", "fact": "...", "impact": "...", "stage": "一读通过",
                   "tone": "warn", "source_url": "...", "source_date": "..."}],
  "directions": [{"theme": "...", "product_keys": ["ozon:..."]}],
  "watch_signals": ["..."],
  "platform_background": ["Ozon 2026 Q3 GMV 1.6 万亿 ₽（+42%），订单 12 亿单（+76%）"]
}
```

## 3. 深度调研用到的工具

### `claim_research_task({worker_id, lease_seconds})`
原子领取一个任务。`lease_seconds` 用 900。WorkBuddy 必须先获得 Seerfar 会话锁，`worker_id` 必须与持锁标识一致，一轮持锁期间最多串行领取 5 件，达到上限返回 `null`。没有可领取的任务（队列空或已达并发上限）时返回 `null`。返回：

```json
{"task_id": "t_01J...", "lease_token": "lt_...", "lease_until": "...",
 "product_key": "ozon:...", "sku": "...", "title_ru": "...", "core_keyword_ru": "...",
 "attempt": 1, "priority": 0, "requested_at": "...", "user_note": null,
 "previous_report_version": null}
```

### `heartbeat_research_task({task_id, lease_token, step, progress_pct})`
续租到 `now + 900 秒`，返回 `{ok, lease_until}`。每完成一个步骤调用一次；某一步预计要很久时，中途也要调用。两次之间建议不超过 5 分钟，绝对不能超过 15 分钟（租约时长）。返回 `LEASE_LOST` 或 `TASK_CANCELED` 时立即停止。

### `submit_research_report({task_id, lease_token, report, markdown})`
提交报告并把任务标记为完成，返回 `{ok, report_id, version}`。令牌不匹配时返回 `LEASE_LOST`，报告只会存为孤立草稿。`report` 的结构见 `ozon-deep-research` Skill 的 `references/report-schema.md`。

### `fail_research_task({task_id, lease_token, code, error, retryable})`
`code` 为 `LOCK_BUSY` 时，任务退回队列并且**不计入**尝试次数；其他错误按 `retryable` 决定退回队列还是计入失败（第 3 次失败后标记为失败）。

### `search_inventory({query_zh, query_ru, query_en, category, image_url, limit})`
在客户端缓存的店小秘商品（货盘）中检索相似商品，至少给出一个查询词。返回按相似度排序的列表：

```json
[{"sku_code": "...", "name_cn": "...", "name_en": "...", "category": "...",
  "image_url": "...", "available_stock": 120, "in_transit": 0, "reference_price_cny": 18.5,
  "weight_g": 340, "dims_cm": [12, 8, 6], "sku_status": "slow_moving",
  "dangerous_type": "none", "similarity": 0.82, "match_on": ["name", "category"]}]
```

`sku_status`：`on_sale` 在售、`hot` 热销、`new` 新品、`slow_moving` 滞销、`clearance` 清仓、`discontinued` 停售。`dangerous_type`：`none`、`battery_inside` 含电、`battery_only` 纯电、`liquid` 液体、`powder` 粉末、`paste` 膏体、`magnetic` 带磁、`other`。

### `get_product_history({product_key, days})`
返回该商品在客户端里的历史：

```json
{"snapshots": [{"date": "...", "price_rub": 0, "sales_30d": 0, "rating": 0, "reviews": 0, "sellers": null}],
 "recommendations": [{"date": "...", "tier": "main", "total_score": 4.0}],
 "decisions": [{"at": "...", "action": "watch", "reason_code": null, "note": null}],
 "reports": [{"version": 1, "verdict": "try", "at": "..."}]}
```

### `get_feedback_summary()`
与 `get_run_context` 里的 `feedback` 相同，单独提供以便调研时引用。
