# 深度调研报告结构

版本：2.0（2026-12-14）

`submit_research_report` 需要两个参数：`report`（下面的 JSON）和 `markdown`（同一份内容的可读版本）。客户端根据 JSON 渲染报告页，markdown 用于在 Google Drive 中归档阅读。

## report JSON

```json
{
  "product_key": "ozon:1782345678",
  "verdict": "try",
  "verdict_label": "小批量试",
  "one_liner": "需求处于成长期（同比 +180%），卡 500 g 后采购价上限 ¥38，高于 1688 参考价 ¥22；先用货盘现货 SKU-A12 试 60 件",
  "segment": {
    "keyword_ru": "проектор звездного неба",
    "keyword_zh": "星空投影灯",
    "definition": "标题含 проектор 且不含 детск，排除儿童玩具款",
    "regex_inc": "проектор", "regex_exc": "детск",
    "links": 64, "share_of_keyword_sales_pct": 71
  },
  "why_it_sells": {
    "compare": [["价格中位数 ₽", "1,290", "990"], ["月销中位数", "1,850", "210"]],
    "common_points": ["…带出现率或中位数…"],
    "differences": ["…带两边的数字…"],
    "title_words": [["космонавт", 60, 18]],
    "cross_border": {"sellers": 5, "sales_share_pct": 34,
                     "examples": [{"sku": "...", "price_rub": 1090, "sales_30d": 1320, "reviews": 58}]}
  },
  "lifecycle": {
    "stage": "growth",
    "stage_label": "成长期",
    "confidence": "high",
    "evidence": ["同比 +180%（2025-11 → 2026-11）", "新链接占销量 44%", "卖家数 30 天内从 41 增加到 57"],
    "trend_24m": [["2025-01", 31.2], ["2025-02", 28.4]],
    "yoy_pct": 180,
    "forecast_3m": {"low_k": 150, "high_k": 210, "basis": "去年同期形状 × 今年同比倍数"}
  },
  "inventory_match": [
    {"sku_code": "A12", "name_cn": "...", "image_url": "...", "similarity": 0.86,
     "available_stock": 240, "reference_price_cny": 21.5, "weight_g": 410, "sku_status": "slow_moving",
     "suggestion": "直接上架", "reason": "同款，缺『定时』功能，标题需注明"}
  ],
  "economics": {
    "price_rub": 1290, "weight_g": 450, "logistics_group": "Extra Small", "logistics_cny": 16.0,
    "commission_pct": 12, "purchase_ceiling_cny": 38.2,
    "line_scenario": {"price_rub": 1490, "weight_g": 480, "purchase_ceiling_cny": 46.0},
    "assumptions": {"ads_pct": 8, "payout_fx_pct": 2, "target_margin_pct": 15, "return_rate_pct": 17,
                    "fx_rub_per_cny": 12.44, "calibrated": false},
    "reference_cost_cny": 22.0, "reference_cost_source": "货盘 A12 采购参考价",
    "est_margin_pct_at_reference": 31
  },
  "pricing": {"bands": [[1000, 38], [1250, 27]], "band_width": 250,
              "advice": "1,290–1,490 ₽：落在销量最集中的价格带，并且不超过 1,500 ₽ 的物流线",
              "first_order_discount_rub": 150},
  "stocking": {"first_batch": "60 件（货盘现货）", "reorder_cycle": "每 2 周",
               "stop_date": null, "battery_note": null},
  "listing": {"title_ru": "...", "title_zh": "...",
              "must_have_points": ["..."], "main_image_points": ["..."]},
  "risks": ["..."],
  "sources": [{"label": "Seerfar 关键词前 100（近 30 天）", "url": "https://www.seerfar.cn/admin/product-search?keyword=...", "date": "2026-12-15"}],
  "data_as_of": "2026-12-15"
}
```

## 字段规则

- `verdict`：`go` 做、`try` 小批量试、`watch` 观察、`no` 不建议；判断条件见 `research-method.md` 第九节。
- `lifecycle.stage`：`introduction` 导入期、`growth` 成长期、`maturity` 成熟期、`decline` 衰退期。`confidence`：`high`、`medium`、`low`。
- `trend_24m`：`[月份, 月搜索量（千次）]`，按时间从早到晚排列。拿不到时填空数组，并在 `risks` 里写明。
- `inventory_match`：没有匹配时填空数组。`suggestion` 只能是「直接上架」「借鉴改款」「仅参考」之一。
- 拿不到的值填 `null`，不要编造。

## markdown 结构

与 JSON 一一对应，标题固定为：

1. 结论
2. 为什么卖得好
3. 生命周期判断
4. 货盘匹配
5. 经营测算
6. 定价、备货与 listing
7. 风险
8. 数据来源

整篇控制在 1,500 字以内。数字和 JSON 中的完全一致。
