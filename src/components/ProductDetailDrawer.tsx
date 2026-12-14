import React from "react";
import {
  X,
  ExternalLink,
  AlertTriangle,
  Sparkles,
  CheckCircle2,
  Microscope,
  Eye,
} from "lucide-react";
import {
  DECISION_LABELS,
  TIER_LABELS,
  type ExploreCardItem,
} from "../types/api";
import { openExternalUrl, resolveImageSrc } from "../lib/tauri";

const SCORE_DIMS: {
  key: keyof NonNullable<ExploreCardItem["scores"]>;
  label: string;
}[] = [
  { key: "demand", label: "需求规模" },
  { key: "trend", label: "增长趋势" },
  { key: "comp", label: "竞争空间" },
  { key: "proof", label: "先例验证" },
  { key: "after", label: "售后风险" },
  { key: "window", label: "时间窗口" },
  { key: "ship", label: "物流合规" },
];

interface ProductDetailDrawerProps {
  item: ExploreCardItem | null;
  open: boolean;
  onClose: () => void;
  onQuickAction?: (
    productKey: string,
    action: "candidate" | "watch" | "research"
  ) => Promise<void>;
  onJumpToReport?: (productKey: string) => void;
}

export const ProductDetailDrawer: React.FC<ProductDetailDrawerProps> = ({
  item,
  open,
  onClose,
  onQuickAction,
  onJumpToReport,
}) => {
  if (!open || !item) return null;

  const imgSrc = resolveImageSrc(item.cached_images[0], item.image_urls[0]);
  const kw = item.core_keyword;
  const ozonUrl = item.ozon_url || `https://www.ozon.ru/product/${item.sku}/`;

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end"
      style={{ background: "rgba(15, 23, 42, 0.28)", backdropFilter: "blur(2px)" }}
      onClick={onClose}
    >
      <aside
        className="glass-sheet h-full w-[500px] max-w-[94vw] flex flex-col overflow-hidden"
        style={{ borderLeft: "1px solid var(--border-subtle)" }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          className="px-5 py-4 flex items-start justify-between gap-3 shrink-0"
          style={{ borderBottom: "1px solid var(--border-subtle)" }}
        >
          <div className="min-w-0">
            <div className="flex items-center gap-2 flex-wrap mb-1">
              <span
                className="text-[11px] font-semibold px-2 py-0.5 rounded-full"
                style={{
                  background: "rgba(59, 130, 246, 0.14)",
                  color: "var(--accent-blue)",
                }}
              >
                {TIER_LABELS[item.tier] || item.tier} · {item.total_score.toFixed(2)} 分
              </span>
              {item.current_decision && (
                <span
                  className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                  style={{
                    background: "var(--pill-bg)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {DECISION_LABELS[item.current_decision] || item.current_decision}
                </span>
              )}
              {item.has_research_report && item.latest_verdict_label && (
                <button
                  type="button"
                  onClick={() => onJumpToReport?.(item.product_key)}
                  className="text-[11px] font-semibold px-2 py-0.5 rounded-full border-0 cursor-pointer"
                  style={{
                    background: "rgba(16, 185, 129, 0.14)",
                    color: "var(--accent-emerald)",
                  }}
                >
                  深度调研：{item.latest_verdict_label} ↗
                </button>
              )}
            </div>
            <h3 className="text-[15.5px] font-semibold leading-snug">
              {item.title_zh || item.title_ru}
            </h3>
            <div
              className="text-[11.5px] mt-0.5 truncate"
              style={{ color: "var(--text-muted)" }}
            >
              {item.title_ru}
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-full cursor-pointer border-0 shrink-0"
            style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
            aria-label="关闭详情"
          >
            <X size={15} />
          </button>
        </div>

        {/* Scrollable Content */}
        <div className="flex-1 overflow-y-auto px-5 py-4 flex flex-col gap-4">
          {/* Top summary card with image + 3 core numbers */}
          <div className="flex gap-3.5 items-center rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
            {imgSrc && (
              <img
                src={imgSrc}
                alt={item.title_zh || item.title_ru}
                className="w-20 h-20 rounded-lg object-cover shrink-0 bg-white"
              />
            )}
            <div className="flex-1 min-w-0">
              <div className="grid grid-cols-3 gap-2 text-center">
                <div>
                  <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                    售价
                  </div>
                  <div className="num text-[14px] font-bold">
                    {item.price_rub != null ? `${Math.round(item.price_rub)} ₽` : "—"}
                  </div>
                </div>
                <div>
                  <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                    30 天销量
                  </div>
                  <div className="num text-[14px] font-bold">
                    {item.sales_30d != null ? item.sales_30d.toLocaleString() : "—"}
                  </div>
                </div>
                <div>
                  <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                    采购上限
                  </div>
                  <div
                    className="num text-[14px] font-bold"
                    style={{
                      color:
                        (item.purchase_ceiling_cny ?? 0) > 0
                          ? "var(--accent-emerald)"
                          : "var(--accent-red)",
                    }}
                  >
                    {item.purchase_ceiling_cny != null
                      ? `¥${item.purchase_ceiling_cny.toFixed(1)}`
                      : "—"}
                  </div>
                </div>
              </div>
              <div
                className="flex items-center justify-between text-[11px] mt-2 pt-1.5"
                style={{
                  borderTop: "1px solid var(--border-subtle)",
                  color: "var(--text-muted)",
                }}
              >
                <span>
                  重量 {item.weight_g != null ? `${item.weight_g} g` : "—"} · 评分{" "}
                  {item.rating ?? "—"}（{item.reviews ?? 0} 评）· 上架{" "}
                  {item.launch_date || "—"}
                </span>
                <button
                  type="button"
                  onClick={() => void openExternalUrl(ozonUrl)}
                  className="inline-flex items-center gap-0.5 bg-transparent border-0 p-0 cursor-pointer shrink-0"
                  style={{ color: "var(--accent-blue)" }}
                >
                  <span>Ozon</span>
                  <ExternalLink size={11} />
                </button>
              </div>
            </div>
          </div>

          {/* Selling & Warning Tags */}
          {((item.tags && item.tags.length > 0) ||
            (item.warn_tags && item.warn_tags.length > 0)) && (
            <div className="flex flex-wrap gap-1.5">
              {(item.tags || []).map((t, i) => (
                <span
                  key={`t-${i}`}
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full font-medium"
                  style={{
                    background: "rgba(59, 130, 246, 0.12)",
                    color: "var(--accent-blue)",
                  }}
                >
                  {t}
                </span>
              ))}
              {(item.warn_tags || []).map((t, i) => (
                <span
                  key={`w-${i}`}
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full font-medium"
                  style={{
                    background: "rgba(245, 158, 11, 0.14)",
                    color: "var(--accent-amber)",
                  }}
                >
                  {t}
                </span>
              ))}
            </div>
          )}

          {/* Full Reasons */}
          {item.reasons.length > 0 && (
            <section>
              <h4 className="text-[12.5px] font-semibold mb-2">
                为什么推荐给你（全部 {item.reasons.length} 条依据）
              </h4>
              <ul className="flex flex-col gap-1.5 text-[12.5px] leading-relaxed">
                {item.reasons.map((r, i) => (
                  <li
                    key={i}
                    className="flex items-start gap-2 rounded-lg px-3 py-2"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <CheckCircle2
                      size={13}
                      className="shrink-0 mt-0.5"
                      style={{ color: "var(--accent-emerald)" }}
                    />
                    <span>{r}</span>
                  </li>
                ))}
              </ul>
            </section>
          )}

          {/* Core Keyword 6 Complete Metrics */}
          {kw && (
            <section>
              <div className="flex items-baseline justify-between mb-2">
                <h4 className="text-[12.5px] font-semibold">核心词 6 项指标（近 30 天）</h4>
                <span className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
                  {kw.ru} {kw.zh ? `· ${kw.zh}` : ""}
                </span>
              </div>
              <div className="grid grid-cols-3 gap-2">
                {[
                  ["月搜索量", kw.monthly_searches != null ? kw.monthly_searches.toLocaleString() : "—", "var(--text-primary)"],
                  [
                    "搜索环比",
                    kw.search_growth_pct != null
                      ? `${kw.search_growth_pct > 0 ? "+" : ""}${kw.search_growth_pct.toFixed(1)}%`
                      : "—",
                    (kw.search_growth_pct ?? 0) >= 30
                      ? "var(--accent-emerald)"
                      : (kw.search_growth_pct ?? 0) < 0
                        ? "var(--accent-red)"
                        : "var(--text-primary)",
                  ],
                  [
                    "市场空间",
                    kw.market_space != null ? String(Math.round(kw.market_space)) : "—",
                    (kw.market_space ?? 0) >= 100
                      ? "var(--accent-emerald)"
                      : (kw.market_space ?? 999) < 30
                        ? "var(--accent-amber)"
                        : "var(--text-primary)",
                  ],
                  [
                    "转化集中度",
                    kw.concentration_pct != null ? `${kw.concentration_pct.toFixed(1)}%` : "—",
                    (kw.concentration_pct ?? 100) <= 35
                      ? "var(--accent-emerald)"
                      : (kw.concentration_pct ?? 0) >= 45
                        ? "var(--accent-red)"
                        : "var(--text-primary)",
                  ],
                  [
                    "退货/取消率",
                    kw.return_rate_pct != null ? `${kw.return_rate_pct.toFixed(1)}%` : "—",
                    (kw.return_rate_pct ?? 99) <= 12
                      ? "var(--accent-emerald)"
                      : (kw.return_rate_pct ?? 0) > 20
                        ? "var(--accent-red)"
                        : "var(--accent-amber)",
                  ],
                  [
                    "关键词均价",
                    kw.avg_price_rub != null ? `${Math.round(kw.avg_price_rub).toLocaleString()} ₽` : "—",
                    "var(--text-primary)",
                  ],
                ].map(([label, val, color]) => (
                  <div
                    key={String(label)}
                    className="rounded-xl p-2.5"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                      {label}
                    </div>
                    <div
                      className="num text-[14px] font-bold mt-0.5"
                      style={{ color: String(color) }}
                    >
                      {val}
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Cross-Border Precedent SKUs Table */}
          <section>
            <h4 className="text-[12.5px] font-semibold mb-2">
              跨境同款先例（点击直达 Ozon 对标同行）
            </h4>
            {item.precedents.length === 0 ? (
              <div
                className="rounded-xl px-3 py-2.5 text-[12px]"
                style={{ background: "var(--pill-bg)", color: "var(--text-muted)" }}
              >
                当前标杆 SKU{" "}
                <button
                  type="button"
                  onClick={() => void openExternalUrl(ozonUrl)}
                  className="bg-transparent border-0 p-0 cursor-pointer underline"
                  style={{ color: "var(--accent-blue)" }}
                >
                  {item.sku}
                </button>{" "}
                为本品类代表跨境新链接，可在发起「深度调研」后查看全关键词前 100 同行明细。
              </div>
            ) : (
              <div className="rounded-xl overflow-hidden" style={{ background: "var(--pill-bg)" }}>
                <table className="w-full text-[12px] border-collapse">
                  <thead>
                    <tr
                      style={{
                        color: "var(--text-muted)",
                        borderBottom: "1px solid var(--border-subtle)",
                      }}
                    >
                      <th className="text-left py-2 px-3 font-medium">同行 SKU</th>
                      <th className="text-right py-2 px-2 font-medium">售价</th>
                      <th className="text-right py-2 px-2 font-medium">30天销量</th>
                      <th className="text-right py-2 px-2 font-medium">增速</th>
                      <th className="text-right py-2 px-3 font-medium">评价</th>
                    </tr>
                  </thead>
                  <tbody>
                    {item.precedents.map((pr) => (
                      <tr
                        key={pr.sku}
                        style={{ borderBottom: "1px solid var(--border-subtle)" }}
                      >
                        <td className="py-2 px-3">
                          <button
                            type="button"
                            onClick={() =>
                              void openExternalUrl(
                                `https://www.ozon.ru/product/${pr.sku}/`
                              )
                            }
                            className="inline-flex items-center gap-1 num font-medium bg-transparent border-0 p-0 cursor-pointer"
                            style={{ color: "var(--accent-blue)" }}
                          >
                            <span>{pr.sku}</span>
                            <ExternalLink size={10} />
                          </button>
                        </td>
                        <td className="num text-right py-2 px-2">
                          {pr.price_rub != null ? `${Math.round(pr.price_rub)} ₽` : "—"}
                        </td>
                        <td className="num text-right py-2 px-2 font-semibold">
                          {pr.sales_30d != null ? pr.sales_30d.toLocaleString() : "—"}
                        </td>
                        <td
                          className="num text-right py-2 px-2"
                          style={{
                            color:
                              (pr.growth_pct ?? 0) >= 0
                                ? "var(--accent-emerald)"
                                : "var(--accent-red)",
                          }}
                        >
                          {pr.growth_pct != null
                            ? `${pr.growth_pct > 0 ? "+" : ""}${Math.round(pr.growth_pct)}%`
                            : "—"}
                        </td>
                        <td className="num text-right py-2 px-3">
                          {pr.reviews ?? "—"}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          {/* Bilingual Long-Tail Keywords Table */}
          {item.long_tail.length > 0 && (
            <section>
              <h4 className="text-[12.5px] font-semibold mb-2">
                高增细分长尾词（选款差异化卖点参考）
              </h4>
              <div className="rounded-xl overflow-hidden" style={{ background: "var(--pill-bg)" }}>
                <table className="w-full text-[12px] border-collapse">
                  <thead>
                    <tr
                      style={{
                        color: "var(--text-muted)",
                        borderBottom: "1px solid var(--border-subtle)",
                      }}
                    >
                      <th className="text-left py-2 px-3 font-medium">俄语词 / 中文含义</th>
                      <th className="text-right py-2 px-2 font-medium">月搜索</th>
                      <th className="text-right py-2 px-3 font-medium">环比</th>
                    </tr>
                  </thead>
                  <tbody>
                    {item.long_tail.map((lt, idx) => (
                      <tr
                        key={idx}
                        style={{ borderBottom: "1px solid var(--border-subtle)" }}
                      >
                        <td className="py-2 px-3">
                          <div className="font-medium">{lt.ru}</div>
                          {lt.zh && (
                            <div
                              className="text-[11px]"
                              style={{ color: "var(--text-muted)" }}
                            >
                              {lt.zh}
                            </div>
                          )}
                        </td>
                        <td className="num text-right py-2 px-2">
                          {lt.monthly_searches != null
                            ? lt.monthly_searches.toLocaleString()
                            : "—"}
                        </td>
                        <td
                          className="num text-right py-2 px-3 font-semibold"
                          style={{
                            color:
                              (lt.growth_pct ?? 0) >= 30
                                ? "var(--accent-emerald)"
                                : (lt.growth_pct ?? 0) < 0
                                  ? "var(--accent-red)"
                                  : "var(--text-primary)",
                          }}
                        >
                          {lt.growth_pct != null
                            ? `${lt.growth_pct > 0 ? "+" : ""}${lt.growth_pct.toFixed(1)}%`
                            : "—"}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          )}

          {/* 7-Dimension Score Bars */}
          {item.scores && (
            <section>
              <h4 className="text-[12.5px] font-semibold mb-2">
                7 维综合评分拆解（满分 5.0）
              </h4>
              <div className="rounded-xl p-3 flex flex-col gap-2" style={{ background: "var(--pill-bg)" }}>
                {SCORE_DIMS.map((d) => {
                  const v = Number(item.scores?.[d.key] ?? 0);
                  return (
                    <div
                      key={d.key}
                      className="grid items-center gap-2.5 text-[12px]"
                      style={{ gridTemplateColumns: "64px 1fr 28px" }}
                    >
                      <span style={{ color: "var(--text-secondary)" }}>{d.label}</span>
                      <div
                        className="h-2 rounded-full overflow-hidden"
                        style={{ background: "var(--bar-track)" }}
                      >
                        <div
                          className="h-full rounded-full"
                          style={{
                            width: `${(v / 5) * 100}%`,
                            background:
                              v <= 2 ? "var(--accent-amber)" : "var(--accent-blue)",
                          }}
                        />
                      </div>
                      <span className="num text-right font-semibold">{v.toFixed(1)}</span>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* Risks & Economics Assumptions */}
          {(item.risks.length > 0 || item.est?.assumptions_note) && (
            <section>
              <h4 className="text-[12.5px] font-semibold mb-2">风险提示与测算假设</h4>
              <div
                className="rounded-xl p-3 flex flex-col gap-1.5 text-[12.5px]"
                style={{
                  background: "rgba(245, 158, 11, 0.10)",
                  border: "1px solid rgba(245, 158, 11, 0.25)",
                }}
              >
                {item.risks.map((rk, i) => (
                  <div key={i} className="flex items-start gap-2">
                    <AlertTriangle
                      size={13}
                      className="shrink-0 mt-0.5"
                      style={{ color: "var(--accent-amber)" }}
                    />
                    <span>{rk}</span>
                  </div>
                ))}
                {item.est?.assumptions_note && (
                  <div
                    className="text-[11.5px] pt-1.5 mt-1"
                    style={{
                      borderTop: "1px solid rgba(245, 158, 11, 0.22)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    测算口径：{item.est.assumptions_note}
                  </div>
                )}
              </div>
            </section>
          )}

          {/* Historical Feedback Adjustments */}
          {item.feedback_adjustments.length > 0 && (
            <section>
              <h4 className="text-[12.5px] font-semibold mb-1.5">历史经营反馈校准</h4>
              <div className="rounded-xl p-3 text-[12px] flex flex-col gap-1" style={{ background: "var(--pill-bg)" }}>
                {item.feedback_adjustments.map((fa, i) => (
                  <div key={i}>• {fa}</div>
                ))}
              </div>
            </section>
          )}
        </div>

        {/* Optional Quick Action Footer */}
        {onQuickAction && (
          <div
            className="px-5 py-3 flex items-center gap-2 shrink-0"
            style={{ borderTop: "1px solid var(--border-subtle)" }}
          >
            <button
              type="button"
              onClick={() => void onQuickAction(item.product_key, "research")}
              className="flex-1 inline-flex items-center justify-center gap-1.5 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
              style={{ background: "var(--accent-blue)" }}
            >
              <Microscope size={14} />
              <span>发起深度调研</span>
            </button>
            <button
              type="button"
              onClick={() => void onQuickAction(item.product_key, "candidate")}
              className="inline-flex items-center gap-1 px-3 py-2 rounded-xl text-[12.5px] font-medium cursor-pointer border-0"
              style={{
                background: "rgba(16, 185, 129, 0.14)",
                color: "var(--accent-emerald)",
              }}
            >
              <Sparkles size={13} />
              <span>加候选</span>
            </button>
            <button
              type="button"
              onClick={() => void onQuickAction(item.product_key, "watch")}
              className="inline-flex items-center gap-1 px-3 py-2 rounded-xl text-[12.5px] font-medium cursor-pointer border-0"
              style={{
                background: "var(--pill-bg)",
                color: "var(--text-secondary)",
              }}
            >
              <Eye size={13} />
              <span>观察</span>
            </button>
          </div>
        )}
      </aside>
    </div>
  );
};
