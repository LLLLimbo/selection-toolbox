---
name: ozon-deep-research
description: 对 Ozon 选品客户端队列里的单个商品做深度调研：标杆共性与差异、生命周期阶段、自家货盘匹配、采购价上限、定价、备货与 listing，并通过 ozon-selection MCP 领取任务、续租和提交报告。用于 Antigravity 的「深度调研轮询」定时任务。
---

# Ozon 深度调研（v2.1）

本 Skill 由 Antigravity 的定时任务每 10 分钟运行一次，每次最多处理一个任务。用户在 Ozon 选品客户端里点「深度调研」后，任务进入队列。本 Skill 先领取任务，然后在 Seerfar 和货盘数据中完成调研，最后把结构化报告提交回客户端。

开始前先读三份参考文件：

- `references/research-method.md`：调研方法，包括细分、标杆对比、生命周期、货盘匹配、测算、定价、备货、listing 和结论规则。
- `references/report-schema.md`：报告的 JSON 结构和 markdown 结构。
- `references/mcp-contract.md`：每个工具的入参和返回结构。

## 运行规则

- **不要向人提问。** 运行时没有人值守。遇到需要判断的情况，按参考文件的规则处理，并把判断写进报告。
- **先拿锁，再领任务。** 先拿 Seerfar 会话锁，再领取任务。拿不到锁就直接结束，不碰任何任务。这样，上一轮还没跑完时，这一轮会安静地退出，不会抢占任务，也不会和别的 Agent 互相顶号。
- **租约失效立即停止。** 任何工具返回 `LEASE_LOST` 或 `TASK_CANCELED` 时，立即停止：不要再心跳，也不要提交，直接进入收尾。
- **只读页面，不重放接口。** 只通过页面操作和读取页面已显示的内容获取 Seerfar 数据，包括关键词趋势脚本旁听到的页面请求响应。不要从页面请求里复制鉴权信息去自己请求接口。
- **密码只用于登录。** `get_credential` 返回的密码只能输入到 Seerfar 登录框，不要出现在报告或任何工具参数里。
- **锁必须释放。** 无论结果如何，结束前都要调用 `release_session_lock`。

## 第 0 步：拿锁，领任务

1. 调用 `ping()`。失败就结束。
2. 生成本次运行的标识：`worker_id = "research-" + 当前时间戳`。
3. 调用 `acquire_session_lock({system: "seerfar", holder: worker_id, ttl_seconds: 2700})`。返回 `LOCK_HELD` 时立即结束，什么也不做。
4. 调用 `claim_research_task({worker_id, lease_seconds: 900})`。返回 `null` 时，释放锁后结束。
5. 记下 `task_id` 和 `lease_token`。之后每次心跳、提交或报告失败都要带上这两个值。

## 第 1 步：准备（心跳：`prepare`）

1. 调用 `get_run_context({purpose: "research"})`，取 `economics`、`calibration` 和 `feedback`。
2. 调用 `get_product_history({product_key, days: 365})`，查看这个商品以往的快照、推荐档位、决策和报告。如果有旧报告（`previous_report_version` 不为空），这次要重点说明和上次相比有什么变化。
3. 调用 `get_credential({system: "seerfar"})`，登录 Seerfar。登录页出现验证码、短信验证或账号异常时，不要尝试绕过，调用 `fail_research_task`（`code: "LOGIN_BLOCKED"`，`retryable: true`），然后收尾。
4. 调用 `heartbeat_research_task({task_id, lease_token, step: "prepare", progress_pct: 10})`。

## 第 2 步：细分与标杆对比（心跳：`benchmark`）

1. 打开 `https://www.seerfar.cn/admin/product-search?keyword=<URL 编码的核心俄语关键词>`，每页改为 100 行。核心关键词取任务里的 `core_keyword_ru`；为空时，根据商品标题确定一个。
2. 粘贴执行 `scripts/seerfar_top100_analysis.js`。先调用 `JSON.stringify(window.__deep(null, null))` 看全貌，再用标题正则圈出真正的细分，调用 `window.__deep(inc, exc)`（方法见 `research-method.md` 第一、二节）。细分内部价格差异很大时，分别跑子细分。
3. 整理出 `segment` 和 `why_it_sells`，然后心跳（`progress_pct: 35`）。

## 第 3 步：趋势与生命周期（心跳：`lifecycle`）

1. 打开 `https://www.seerfar.cn/admin/keyword-detail?keyword=<编码>&platform=OZON`，粘贴执行 `scripts/keyword_trend_hook.js`。
2. 用页面顶部的关键词输入框，依次搜索核心词和 1–2 个增长最快的长尾词。每次等图表加载完成，然后调用 `JSON.stringify(window.__trend())`。
3. 结合 `__deep` 输出里的 `newLinks`、`top10share`、`priceQ`，以及 `get_product_history` 的快照，按 `research-method.md` 第三节判断生命周期阶段和把握程度，并给出未来 3 个月的搜索量区间。计算同比 `yoy_pct` 时必须对比最近一个完整月（忽略当月未满月数据）。
4. 心跳（`progress_pct: 55`）。

## 第 4 步：货盘匹配（心跳：`inventory`）

按 `research-method.md` 第四节，用中文品名、俄语核心词和英文品名分别调用 `search_inventory`，传入类目和标杆主图地址。逐个查看图片和名称，确认是否真的匹配，再给出建议。然后心跳（`progress_pct: 70`）。

## 第 5 步：测算、定价、备货、listing（心跳：`economics`）

1. 按 `research-method.md` 第五节使用 4 档物流表（`Extra Small / Budget / Small / Big`）计算采购价上限，同时给出卡在 500 g / 1,500 ₽ 线以内的方案。参考采购价优先用货盘匹配的 `reference_price_cny`；没有时，可以用网络检索公开的 1688 报价作为数量级参考，并记下链接和日期。
2. 按第六至八节写定价、备货和 listing。
3. 心跳（`progress_pct: 85`）。

## 第 6 步：结论与提交

1. 按 `research-method.md` 第九节给出结论和 `one_liner`。
2. 按 `references/report-schema.md` 组装 `report` JSON 和 `markdown`，提交前逐项核对数字。
3. 调用 `submit_research_report({task_id, lease_token, report, markdown})`。
   - 返回 `VALIDATION`：按提示修正，再提交一次；
   - 返回 `LEASE_LOST`：说明这个任务已经交给别的执行者，停止，不要重试。

## 收尾（任何情况都执行）

- 中途出错、但还持有租约时，调用 `fail_research_task({task_id, lease_token, code, error, retryable})`。页面暂时打不开、Seerfar 掉线这类可以恢复的问题，`retryable` 设为 `true`；商品已下架、关键词完全查不到数据这类无法恢复的问题，设为 `false`。
- 调用 `release_session_lock({system: "seerfar", holder: worker_id})`。
- 单次运行接近 40 分钟仍未完成时，先用同一个 `holder` 调用 `acquire_session_lock` 续期，并继续按时心跳。

## 常见问题

- **数据加载慢**：页面数据加载需要时间。读到空表时，等几秒再读。
- **新窗口被拦截**：Seerfar 的「100」按钮和关键词链接用 `window.open` 打开新窗口，可能会被拦截。直接拼出上面的 URL 并导航过去。
- **会话被挤下线**：Seerfar 同一账号只能在一处登录。如果中途被挤下线，最多重新登录一次；再次掉线时，用 `fail_research_task`（`retryable: true`）收尾。
- **关键词趋势读不到**：`__trend()` 返回空对象时，说明钩子安装晚于请求。刷新页面后重新粘贴脚本，再搜索一次。仍然拿不到时，`trend_24m` 填空数组，生命周期判断的把握程度最高只能是 `medium`。
- **Seerfar 的毛利率**：Seerfar 的 Gross Margin 是估算值，区分度低。经营测算必须用 `economics` 参数和参考采购价重新计算。
