import React from "react";
import {
  ExternalLink,
  Calendar,
  AlertTriangle,
  CheckCircle2,
  Compass,
  TrendingUp,
  ArrowRight,
  Eye,
  Building2,
} from "lucide-react";
import { openExternalUrl } from "../lib/tauri";
import { formatInsightCycleLabel } from "../lib/systemTheme";
import type { ExploreCardItem } from "../types/api";

interface MarketInsightPanelProps {
  insight: Record<string, any> | null | undefined;
  runDate?: string | null;
  products?: ExploreCardItem[];
  insightIntervalDays?: number;
  onJumpToProduct?: (productKey: string) => void;
  onJumpToQueue?: () => void;
}

export const MarketInsightPanel: React.FC<MarketInsightPanelProps> = ({
  insight,
  runDate,
  products = [],
  insightIntervalDays = 7,
  onJumpToProduct,
  onJumpToQueue,
}) => {
  if (!insight) {
    return (
      <div className="glass-l2 rounded-2xl p-10 text-center max-w-[540px] mx-auto my-8">
        <TrendingUp
          size={30}
          strokeWidth={1.4}
          className="mx-auto mb-3"
          style={{ color: "var(--text-muted)" }}
        />
        <h3 className="text-[16px] font-semibold mb-1.5">暂无市场大盘洞察</h3>
        <p className="text-[13px]" style={{ color: "var(--text-secondary)" }}>
          自动选品将按设定周期（当前：{formatInsightCycleLabel(insightIntervalDays)}）生成最新一期完整俄语区市场大盘（含高增跨境类目、未来 4 个月消费日历、税费与汇率预警）。
        </p>
      </div>
    );
  }

  const kpis: any[] = Array.isArray(insight.kpis) ? insight.kpis : [];
  const growth: any[] = Array.isArray(insight.growth) ? insight.growth : [];
  const calendar: any[] = Array.isArray(insight.calendar) ? insight.calendar : [];
  const topCategories: any[] = Array.isArray(insight.top_categories)
    ? insight.top_categories
    : [];
  const environment: any[] = Array.isArray(insight.environment)
    ? insight.environment
    : [];
  const directions: any[] = Array.isArray(insight.directions)
    ? insight.directions
    : [];
  const watchSignals: string[] = Array.isArray(insight.watch_signals)
    ? insight.watch_signals
    : [];
  const platformBg: string[] = Array.isArray(insight.platform_background)
    ? insight.platform_background
    : [];

  const maxGrowth = Math.max(
    100,
    ...growth.map((g) => Number(g.sales_growth_pct) || 0)
  );
  const productByKey = new Map(products.map((p) => [p.product_key, p]));

  return (
    <div className="flex flex-col gap-5">
      {/* 1. Headline & Subline */}
      <section className="glass-l2 rounded-2xl p-6">
        <div className="flex items-start justify-between gap-4 flex-wrap">
          <div className="max-w-[780px]">
            {runDate && (
              <div
                className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11.5px] font-medium mb-2.5"
                style={{
                  background: "rgba(59, 130, 246, 0.12)",
                  color: "var(--accent-blue)",
                }}
              >
                <TrendingUp size={12} />
                <span>市场大盘 · {runDate}</span>
              </div>
            )}
            <h2 className="text-[21px] font-bold leading-snug mb-2">
              {insight.headline || "最新 Ozon 跨境市场洞察"}
            </h2>
            {insight.subline && (
              <p
                className="text-[13.5px] leading-relaxed"
                style={{ color: "var(--text-secondary)" }}
              >
                {insight.subline}
              </p>
            )}
          </div>
          {onJumpToQueue && (
            <button
              type="button"
              onClick={onJumpToQueue}
              className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer shrink-0"
              style={{ background: "var(--accent-blue)" }}
            >
              <span>开始今日选品</span>
              <ArrowRight size={14} />
            </button>
          )}
        </div>

        {/* 2. 4 KPIs with clickable source links */}
        {kpis.length > 0 && (
          <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 mt-5">
            {kpis.map((k, idx) => (
              <div
                key={idx}
                className="rounded-xl p-4 flex flex-col justify-between"
                style={{
                  background: "var(--pill-bg)",
                  borderTop:
                    idx === 3
                      ? "3px solid var(--accent-amber)"
                      : "3px solid var(--accent-blue)",
                }}
              >
                <div>
                  <div className="num text-[24px] font-bold leading-tight">
                    {k.value}
                  </div>
                  <div
                    className="text-[12.5px] mt-1 leading-snug"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {k.label}
                  </div>
                </div>
                {(k.source_url || k.source_date) && (
                  <div className="mt-2.5 pt-2" style={{ borderTop: "1px solid var(--border-subtle)" }}>
                    {k.source_url ? (
                      <button
                        type="button"
                        onClick={() => void openExternalUrl(k.source_url)}
                        className="inline-flex items-center gap-1 text-[11px] bg-transparent border-0 p-0 cursor-pointer"
                        style={{ color: "var(--accent-blue)" }}
                      >
                        <span>数据来源 {k.source_date ? `· ${k.source_date}` : ""}</span>
                        <ExternalLink size={10} />
                      </button>
                    ) : (
                      <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        更新于 {k.source_date}
                      </span>
                    )}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 3 & 4. High-growth cross-border categories + 4-month Russian consumption calendar */}
      {(growth.length > 0 || calendar.length > 0) && (
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
          {growth.length > 0 && (
            <section className="glass-l2 rounded-2xl p-5 lg:col-span-7">
              <h3 className="text-[15px] font-semibold mb-1">
                增长最快的跨境友好类目
              </h3>
              <p
                className="text-[12px] mb-3.5"
                style={{ color: "var(--text-muted)" }}
              >
                近 30 天销量环比与跨境商品占比（仅列均价 500–5,000 ₽、均重 ≤ 1 kg 类目）
              </p>
              <div className="flex flex-col gap-2.5">
                <div
                  className="grid items-center text-[11.5px] font-medium pb-1"
                  style={{
                    gridTemplateColumns: "110px 1fr 56px 64px",
                    color: "var(--text-muted)",
                    borderBottom: "1px solid var(--border-subtle)",
                  }}
                >
                  <span>类目</span>
                  <span>销量增速</span>
                  <span className="text-right">环比</span>
                  <span className="text-right">跨境占比</span>
                </div>
                {growth.map((g, idx) => {
                  const pct = Number(g.sales_growth_pct) || 0;
                  const width = Math.min(100, Math.max(6, (pct / maxGrowth) * 100));
                  return (
                    <div
                      key={idx}
                      className="grid items-center text-[12.5px] gap-2"
                      style={{ gridTemplateColumns: "110px 1fr 56px 64px" }}
                    >
                      <span className="truncate font-medium" title={g.category_zh}>
                        {g.category_zh}
                      </span>
                      <div
                        className="h-2.5 rounded-full overflow-hidden"
                        style={{ background: "var(--bar-track)" }}
                      >
                        <div
                          className="h-full rounded-full"
                          style={{
                            width: `${width}%`,
                            background: "var(--accent-emerald)",
                          }}
                        />
                      </div>
                      <span
                        className="num text-right font-semibold"
                        style={{ color: "var(--accent-emerald)" }}
                      >
                        +{pct}%
                      </span>
                      <span
                        className="num text-right"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {g.cross_border_pct != null
                          ? `${Number(g.cross_border_pct).toFixed(1)}%`
                          : "—"}
                      </span>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {calendar.length > 0 && (
            <section className="glass-l2 rounded-2xl p-5 lg:col-span-5">
              <div className="flex items-center gap-1.5 mb-1">
                <Calendar size={15} style={{ color: "var(--accent-blue)" }} />
                <h3 className="text-[15px] font-semibold">未来 4 个月俄语区消费日历</h3>
              </div>
              <p
                className="text-[12px] mb-3.5"
                style={{ color: "var(--text-muted)" }}
              >
                按跨境新品 3–6 周起量周期倒推，围绕以下节点备货选品
              </p>
              <div className="flex flex-col gap-2">
                {calendar.map((c, idx) => (
                  <div
                    key={idx}
                    className="rounded-xl px-3.5 py-2.5 text-[12.5px]"
                    style={{
                      background: "var(--pill-bg)",
                      borderLeft:
                        idx === 0
                          ? "3px solid var(--accent-amber)"
                          : "3px solid var(--accent-blue)",
                    }}
                  >
                    <div className="flex items-center justify-between gap-2 mb-0.5">
                      <span className="font-semibold">{c.event}</span>
                      <span
                        className="num text-[11px] shrink-0"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {c.date}
                      </span>
                    </div>
                    <div
                      className="text-[12px] leading-relaxed"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {c.implication}
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}
        </div>
      )}

      {/* 5. Top 5 Unfiltered Categories Competition Table */}
      {topCategories.length > 0 && (
        <section className="glass-l2 rounded-2xl p-5">
          <h3 className="text-[15px] font-semibold mb-1">
            竞争格局对照：全站营收 Top 5 大类目
          </h3>
          <p
            className="text-[12px] mb-3"
            style={{ color: "var(--text-muted)" }}
          >
            服饰鞋靴体量最大但退货率高达 41%–51%、跨境占比不足 6%，新跨境卖家应聚焦轻小件中小赛道
          </p>
          <div className="overflow-x-auto">
            <table className="w-full text-[12.5px] border-collapse">
              <thead>
                <tr
                  style={{
                    color: "var(--text-muted)",
                    borderBottom: "1px solid var(--border-subtle)",
                  }}
                >
                  <th className="text-left py-2 pr-3 font-medium">类目</th>
                  <th className="text-right py-2 px-3 font-medium">近 30 天营收</th>
                  <th className="text-right py-2 px-3 font-medium">营收环比</th>
                  <th className="text-right py-2 px-3 font-medium">跨境占比</th>
                  <th className="text-right py-2 px-3 font-medium">出单卖家</th>
                  <th className="text-right py-2 pl-3 font-medium">退货/取消率</th>
                </tr>
              </thead>
              <tbody>
                {topCategories.map((c, idx) => {
                  const ret = Number(c.return_rate_pct ?? 0);
                  return (
                    <tr
                      key={idx}
                      style={{ borderBottom: "1px solid var(--border-subtle)" }}
                    >
                      <td className="py-2.5 pr-3 font-medium">{c.category_zh}</td>
                      <td className="num text-right py-2.5 px-3">
                        {c.revenue_rub
                          ? `${(Number(c.revenue_rub) / 1e8).toFixed(1)} 亿 ₽`
                          : "—"}
                      </td>
                      <td
                        className="num text-right py-2.5 px-3"
                        style={{
                          color:
                            Number(c.growth_pct) >= 0
                              ? "var(--accent-emerald)"
                              : "var(--accent-red)",
                        }}
                      >
                        {c.growth_pct != null
                          ? `${Number(c.growth_pct) > 0 ? "+" : ""}${c.growth_pct}%`
                          : "—"}
                      </td>
                      <td className="num text-right py-2.5 px-3">
                        {c.cross_border_pct != null
                          ? `${Number(c.cross_border_pct).toFixed(1)}%`
                          : "—"}
                      </td>
                      <td className="num text-right py-2.5 px-3">
                        {c.sellers != null ? Number(c.sellers).toLocaleString() : "—"}
                      </td>
                      <td
                        className="num text-right py-2.5 pl-3 font-semibold"
                        style={{
                          color: ret >= 30 ? "var(--accent-red)" : "var(--text-primary)",
                        }}
                      >
                        {c.return_rate_pct != null ? `${ret.toFixed(1)}%` : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </section>
      )}

      {/* 6. External Environment (4 Cards) */}
      {environment.length > 0 && (
        <section>
          <h3 className="text-[15px] font-semibold mb-2.5">
            外部经营环境：直接影响利润的四件事
          </h3>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
            {environment.map((ev, idx) => {
              const isGood = ev.tone === "good";
              return (
                <div
                  key={idx}
                  className="glass-l2 rounded-2xl p-4 flex flex-col justify-between"
                  style={{
                    borderLeft: isGood
                      ? "3.5px solid var(--accent-emerald)"
                      : "3.5px solid var(--accent-amber)",
                  }}
                >
                  <div>
                    <div className="flex items-center justify-between gap-2 mb-1.5">
                      <span className="inline-flex items-center gap-1.5 text-[13.5px] font-semibold">
                        {isGood ? (
                          <CheckCircle2
                            size={14}
                            style={{ color: "var(--accent-emerald)" }}
                          />
                        ) : (
                          <AlertTriangle
                            size={14}
                            style={{ color: "var(--accent-amber)" }}
                          />
                        )}
                        <span>{ev.topic}</span>
                      </span>
                      {ev.stage && (
                        <span
                          className="text-[11px] px-2 py-0.5 rounded-full"
                          style={{
                            background: isGood
                              ? "rgba(16, 185, 129, 0.12)"
                              : "rgba(245, 158, 11, 0.14)",
                            color: isGood
                              ? "var(--accent-emerald)"
                              : "var(--accent-amber)",
                          }}
                        >
                          {ev.stage}
                        </span>
                      )}
                    </div>
                    <p
                      className="text-[12.5px] leading-relaxed mb-2"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {ev.fact}
                    </p>
                    <p className="text-[12.5px] leading-relaxed font-medium">
                      对利润影响：{ev.impact}
                    </p>
                  </div>
                  {(ev.source_url || ev.source_date) && (
                    <div className="mt-2.5 pt-2" style={{ borderTop: "1px solid var(--border-subtle)" }}>
                      {ev.source_url ? (
                        <button
                          type="button"
                          onClick={() => void openExternalUrl(ev.source_url)}
                          className="inline-flex items-center gap-1 text-[11px] bg-transparent border-0 p-0 cursor-pointer"
                          style={{ color: "var(--accent-blue)" }}
                        >
                          <span>查看依据（{ev.source_date || "最新"}）</span>
                          <ExternalLink size={10} />
                        </button>
                      ) : (
                        <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                          日期：{ev.source_date}
                        </span>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* 7. Directions with 1-click jump to specific products */}
      {directions.length > 0 && (
        <section className="glass-l2 rounded-2xl p-5">
          <div className="flex items-center gap-1.5 mb-3">
            <Compass size={15} style={{ color: "var(--accent-blue)" }} />
            <h3 className="text-[15px] font-semibold">本轮实战选品方向</h3>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {directions.map((dir, idx) => {
              const keys: string[] = Array.isArray(dir.product_keys)
                ? dir.product_keys
                : [];
              return (
                <div
                  key={idx}
                  className="rounded-xl p-4 flex flex-col justify-between gap-2.5"
                  style={{ background: "var(--pill-bg)" }}
                >
                  <div>
                    <div className="text-[13.5px] font-semibold mb-1.5">
                      {dir.theme}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {keys.map((pk) => {
                        const prod = productByKey.get(pk);
                        const label = prod
                          ? prod.title_zh || prod.title_ru.slice(0, 18)
                          : pk.replace(/^ozon:/, "SKU ");
                        return (
                          <button
                            key={pk}
                            type="button"
                            onClick={() => onJumpToProduct?.(pk)}
                            disabled={!onJumpToProduct}
                            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[12px] border-0 cursor-pointer transition-colors"
                            style={{
                              background: "var(--card-bg)",
                              color: "var(--accent-blue)",
                              border: "1px solid var(--border-subtle)",
                            }}
                          >
                            <span className="truncate max-w-[180px]">{label}</span>
                            <ArrowRight size={11} />
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* 8 & 9. Watch Signals + Platform Background */}
      {(watchSignals.length > 0 || platformBg.length > 0) && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          {watchSignals.length > 0 && (
            <section className="glass-l2 rounded-2xl p-5">
              <div className="flex items-center gap-1.5 mb-2.5">
                <Eye size={15} style={{ color: "var(--accent-amber)" }} />
                <h3 className="text-[14.5px] font-semibold">
                  观察清单（出现以下信号立即调整）
                </h3>
              </div>
              <ul className="flex flex-col gap-2 text-[12.5px] leading-relaxed pl-4 list-disc">
                {watchSignals.map((sig, i) => (
                  <li key={i} style={{ color: "var(--text-secondary)" }}>
                    {sig}
                  </li>
                ))}
              </ul>
            </section>
          )}

          <section className="glass-l2 rounded-2xl p-5">
            <div className="flex items-center gap-1.5 mb-2.5">
              <Building2 size={15} style={{ color: "var(--accent-blue)" }} />
              <h3 className="text-[14.5px] font-semibold">Ozon 平台背景参考</h3>
            </div>
            <ul className="flex flex-col gap-2 text-[12.5px] leading-relaxed pl-4 list-disc">
              {(platformBg.length > 0
                ? platformBg
                : [
                    "Ozon 订单增速持续快于 GMV 增速，买家趋向高频购入高性价比轻小日用品。",
                    "跨境直发（realFBS）库存留在国内仓，资金周转灵活且可规避海外仓滞销与仓损风险。",
                    "严守 500 g 包装重量线与 1,500 ₽ 售价线，是决定跨境单件利润最关键的两大杠杆。",
                  ]
              ).map((line, i) => (
                <li key={i} style={{ color: "var(--text-secondary)" }}>
                  {line}
                </li>
              ))}
            </ul>
          </section>
        </div>
      )}
    </div>
  );
};
