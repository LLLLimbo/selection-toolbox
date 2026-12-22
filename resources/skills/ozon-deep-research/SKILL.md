---
name: ozon-deep-research
description: 对 Ozon 选品客户端队列里的单个商品做深度调研：标杆共性与差异、生命周期阶段、自家货盘匹配、采购价上限、定价、备货与 listing，并通过任务指定的专属 MCP 连接 领取任务、续租和提交报告。用于选品客户端当前助手的「Ozon 深度调研轮询」任务。
---

# Ozon 深度调研（v2.2）

本 Skill 由选定的桌面助手在本机运行。默认每轮处理一件商品。WorkBuddy 批量模式每小时运行一次，每轮最多依次处理 5 件。用户在 Ozon 选品客户端里点「深度调研」后，任务进入队列。本 Skill 先领取任务，然后在 Seerfar 和货盘数据中完成调研，最后把结构化报告提交回客户端。

开始前先读三份参考文件：

- `references/research-method.md`：调研方法，包括细分、标杆对比、生命周期、货盘匹配、测算、定价、备货、listing 和结论规则。
- `references/report-schema.md`：报告的 JSON 结构和 markdown 结构。
- `references/mcp-contract.md`：每个工具的入参和返回结构。

## 运行规则

- **只用任务指定的连接。** 每轮限用一个完整的 `ozon-selection-<连接 ID>`。连接名缺失、无法限定权限或核对失败时直接结束。禁止试探、改用其他连接或读取本机配置、数据库和钥匙串。
- **核对 Seerfar 账号。** 本轮使用独立浏览器会话。先通过指定连接取得锁和凭据，再核对登录身份。若已有其他账号登录、无法确认身份或无法隔离浏览器会话，停止读取页面和写回业务数据。不得复用其他轮次的登录态、记忆或报告。
- **连接失效立即结束。** 这条规则优先于重试、上报状态和释放锁。收到 `AUTH_REQUIRED`、`UNAUTHORIZED` 或 `ASSISTANT_INACTIVE` 后不再调用任何工具。
- **不要向人提问。** 运行时没有人值守。遇到需要判断的情况，按参考文件的规则处理，并把判断写进报告。
- **先拿锁，再领任务。** 先拿 Seerfar 会话锁，再领取任务。拿不到锁就直接结束，不碰任何任务。这样，上一轮还没跑完时，这一轮会安静地退出，不会抢占任务，也不会和别的 Agent 互相顶号。
- **租约失效立即停止。** 任何工具返回 `LEASE_LOST` 或 `TASK_CANCELED` 时，立即停止：不要再心跳，也不要提交，直接进入收尾。
- **只读页面，不重放接口。** 只通过页面操作和读取页面已显示的内容获取 Seerfar 数据，包括关键词趋势脚本旁听到的页面请求响应。不要从页面请求里复制鉴权信息去自己请求接口。
- **密码只用于登录。** `get_credential` 返回的密码只能输入到 Seerfar 登录框，不要出现在报告或任何工具参数里。
- **锁必须释放。** 无论结果如何，结束前都要调用 `release_session_lock`。

## 第 0 步：拿锁，领任务

1. 只在指定连接调用 `ping()`，失败立即结束，不重试、不登录、不上报失败。
2. 生成本次运行的标识：`worker_id = "research-" + 随机 UUID`。本轮所有领取、续锁与释放使用同一个标识。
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

## WorkBuddy 批量模式

- 仅在任务指令指定批量模式时执行。每次只领取一件，使用独立的 `task_id` 和 `lease_token`，逐件完成心跳和报告提交。不要并发执行。
- 提交成功或单件确定无法恢复并已调用 `fail_research_task(retryable: false)` 后，在同一会话锁下回到第 0 步第 4 项。最多领取 5 件。每件重新读取上下文，已登录且账号一致时沿用本轮会话。
- 队列为空、已领满 5 件或运行满 40 分钟时不再领取。登录异常、会话失效、租约失效或可重试故障时直接收尾，本轮不要重复领取同一商品。

## 收尾（任何情况都执行）

- 中途出错、但还持有租约时，调用 `fail_research_task({task_id, lease_token, code, error, retryable})`。页面暂时打不开、Seerfar 掉线这类可以恢复的问题，`retryable` 设为 `true`；商品已下架、关键词完全查不到数据这类无法恢复的问题，设为 `false`。
- 运行期间，每当持锁接近 40 分钟且当前商品尚未完成，用原 `holder` 调用 `acquire_session_lock` 续期，继续按时心跳。
- 已处理的任务不要重复上报。整轮结束时只释放一次会话锁，调用 `release_session_lock({system: "seerfar", holder: worker_id})`。

## 常见问题

- **数据加载慢**：页面数据加载需要时间。读到空表时，等几秒再读。
- **新窗口被拦截**：Seerfar 的「100」按钮和关键词链接用 `window.open` 打开新窗口，可能会被拦截。直接拼出上面的 URL 并导航过去。
- **会话被挤下线**：Seerfar 同一账号只能在一处登录。如果中途被挤下线，最多重新登录一次；再次掉线时，用 `fail_research_task`（`retryable: true`）收尾。
- **关键词趋势读不到**：`__trend()` 返回空对象时，说明钩子安装晚于请求。刷新页面后重新粘贴脚本，再搜索一次。仍然拿不到时，`trend_24m` 填空数组，生命周期判断的把握程度最高只能是 `medium`。
- **Seerfar 的毛利率**：Seerfar 的 Gross Margin 是估算值，区分度低。经营测算必须用 `economics` 参数和参考采购价重新计算。
