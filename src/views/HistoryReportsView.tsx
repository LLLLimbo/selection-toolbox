import React, { useEffect, useMemo, useState } from "react";
import {
  Calendar,
  Download,
  ExternalLink,
  FileText,
  FolderOpen,
  Microscope,
  Search,
  Sparkles,
} from "lucide-react";
import {
  DECISION_LABELS,
  TIER_LABELS,
  type ExploreCardItem,
  type HtmlExportResult,
  type RecRunDetailResponse,
  type RecRunSummary,
} from "../types/api";
import { api, openExternalUrl, resolveImageSrc } from "../lib/tauri";
import { MarketInsightPanel } from "../components/MarketInsightPanel";
import { ProductDetailDrawer } from "../components/ProductDetailDrawer";

interface HistoryReportsViewProps {
  runs: RecRunSummary[];
  onRefreshAll: () => Promise<void>;
  onJumpToReport: (productKey: string) => void;
}

type DetailTab = "items" | "funnel" | "insight";

export const HistoryReportsView: React.FC<HistoryReportsViewProps> = ({
  runs,
  onRefreshAll,
  onJumpToReport,
}) => {
  const [selectedDate, setSelectedDate] = useState<string>(
    runs[0]?.run_date || ""
  );
  const [onlyInsight, setOnlyInsight] = useState(false);
  const [searchText, setSearchText] = useState("");
  const [tierFilter, setTierFilter] = useState<string>("all");
  const [detailTab, setDetailTab] = useState<DetailTab>("items");
  const [detail, setDetail] = useState<RecRunDetailResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [drawerItem, setDrawerItem] = useState<ExploreCardItem | null>(null);
  const [exporting, setExporting] = useState(false);
  const [exportRes, setExportRes] = useState<HtmlExportResult | null>(null);
  const [actionToast, setActionToast] = useState<string | null>(null);

  useEffect(() => {
    if (!selectedDate && runs.length > 0) {
      setSelectedDate(runs[0].run_date);
    }
  }, [runs, selectedDate]);

  useEffect(() => {
    if (!selectedDate) {
      setDetail(null);
      return;
    }
    setLoading(true);
    setExportRes(null);
    api
      .getRecRunDetail(selectedDate)
      .then((res) => setDetail(res))
      .catch(() => setDetail(null))
      .finally(() => setLoading(false));
  }, [selectedDate]);

  const filteredRuns = useMemo(() => {
    return runs.filter((r) => {
      if (onlyInsight && !r.has_insight) return false;
      if (searchText.trim()) {
        const q = searchText.trim().toLowerCase();
        return (
          r.run_date.toLowerCase().includes(q) ||
          (r.insight_headline || "").toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [runs, onlyInsight, searchText]);

  const filteredItems = useMemo(() => {
    const list = detail?.items ?? [];
    if (tierFilter === "all") return list;
    return list.filter((it) => it.tier === tierFilter);
  }, [detail, tierFilter]);

  const flashToast = (msg: string) => {
    setActionToast(msg);
    window.setTimeout(() => setActionToast(null), 3500);
  };

  const handleQuickAction = async (
    productKey: string,
    action: "candidate" | "watch" | "research"
  ) => {
    await api.submitDecision({
      product_key: productKey,
      action,
      reason_code: null,
      reason_note: null,
    });
    const label =
      action === "research"
        ? "已加入深度调研队列"
        : action === "candidate"
          ? "已加入候选池"
          : "已加入观察池";
    flashToast(label);
    await onRefreshAll();
    if (selectedDate) {
      const fresh = await api.getRecRunDetail(selectedDate);
      setDetail(fresh);
      if (drawerItem?.product_key === productKey) {
        setDrawerItem(
          fresh.items.find((x) => x.product_key === productKey) ?? null
        );
      }
    }
  };

  const handleExportHtml = async () => {
    if (!selectedDate || exporting) return;
    setExporting(true);
    try {
      const res = await api.exportRunHtmlReport(selectedDate);
      setExportRes(res);
    } catch (e) {
      flashToast(`导出失败：${String(e)}`);
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="flex-1 flex overflow-hidden">
      {/* Left 276px Date Timeline */}
      <aside
        className="glass-l1 w-[276px] shrink-0 p-3.5 flex flex-col gap-2.5 overflow-hidden"
        style={{ borderRight: "1px solid var(--border-subtle)" }}
      >
        <div className="px-1">
          <div className="text-[14px] font-bold">历史选品报告</div>
          <div className="text-[11.5px] mt-0.5" style={{ color: "var(--text-muted)" }}>
            按日期归档全部历史日报，随时复盘与导出分享
          </div>
        </div>

        <div className="relative">
          <Search
            size={13}
            className="absolute left-2.5 top-1/2 -translate-y-1/2"
            style={{ color: "var(--text-muted)" }}
          />
          <input
            type="text"
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)}
            placeholder="搜索日期或大盘关键词..."
            className="w-full pl-8 pr-2.5 py-1.5 rounded-xl text-[12px]"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </div>

        <label
          className="flex items-center gap-2 px-1 text-[12px] cursor-pointer select-none"
          style={{ color: "var(--text-secondary)" }}
        >
          <input
            type="checkbox"
            checked={onlyInsight}
            onChange={(e) => setOnlyInsight(e.target.checked)}
          />
          <span>仅看含大盘洞察的周一</span>
        </label>

        <div className="flex-1 overflow-y-auto flex flex-col gap-1.5 pr-0.5">
          {filteredRuns.length === 0 ? (
            <div
              className="rounded-xl p-4 text-center text-[12px] mt-4"
              style={{ background: "var(--pill-bg)", color: "var(--text-muted)" }}
            >
              暂无符合条件的选品记录
            </div>
          ) : (
            filteredRuns.map((r) => {
              const active = r.run_date === selectedDate;
              return (
                <button
                  key={r.run_id}
                  type="button"
                  onClick={() => setSelectedDate(r.run_date)}
                  className="text-left rounded-xl p-3 cursor-pointer transition-all border-0"
                  style={{
                    background: active ? "var(--card-bg)" : "transparent",
                    border: active
                      ? "1px solid var(--border-glass)"
                      : "1px solid transparent",
                    boxShadow: active
                      ? "0 4px 14px rgba(15, 23, 42, 0.05)"
                      : "none",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="inline-flex items-center gap-1.5 num text-[13px] font-bold">
                      <Calendar size={12} style={{ color: "var(--accent-blue)" }} />
                      {r.run_date}
                    </span>
                    {r.has_insight && (
                      <span
                        className="text-[10.5px] px-1.5 py-0.5 rounded-full font-medium"
                        style={{
                          background: "rgba(59, 130, 246, 0.12)",
                          color: "var(--accent-blue)",
                        }}
                      >
                        含大盘
                      </span>
                    )}
                  </div>
                  <div
                    className="num text-[11.5px] mt-1 flex items-center gap-2"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <span>{r.actual_count} 品</span>
                    <span>· 已处理 {r.decided_count}/{r.actual_count}</span>
                    {r.researched_count > 0 && (
                      <span style={{ color: "var(--accent-emerald)" }}>
                        · {r.researched_count} 深调
                      </span>
                    )}
                  </div>
                  {r.insight_headline && (
                    <div
                      className="text-[11.5px] mt-1 truncate"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {r.insight_headline}
                    </div>
                  )}
                </button>
              );
            })
          )}
        </div>
      </aside>

      {/* Right Full Historical Report Archive */}
      <div className="flex-1 flex flex-col overflow-hidden">
        {!selectedDate || loading ? (
          <div
            className="flex-1 flex items-center justify-center text-[13px]"
            style={{ color: "var(--text-muted)" }}
          >
            {loading ? "正在加载该期选品日报..." : "请在左侧选择一期历史选品报告"}
          </div>
        ) : !detail ? (
          <div
            className="flex-1 flex items-center justify-center text-[13px]"
            style={{ color: "var(--text-muted)" }}
          >
            未能读取 {selectedDate} 的选品记录
          </div>
        ) : (
          <>
            {/* Top Toolbar */}
            <header
              className="px-7 py-4 flex items-center justify-between gap-3 flex-wrap shrink-0"
              style={{ borderBottom: "1px solid var(--border-subtle)" }}
            >
              <div>
                <h2 className="text-[17px] font-bold">
                  {detail.run_date} 选品日报（共 {detail.items.length} 品）
                </h2>
                <div className="flex items-center gap-1.5 mt-2">
                  {(
                    [
                      ["items", `当日推荐清单（${detail.items.length}）`],
                      ["funnel", "筛选过程与已否决热门品"],
                      ["insight", detail.insight ? "当日市场大盘" : "当日市场大盘（无）"],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      onClick={() => setDetailTab(id)}
                      className="px-3 py-1.5 rounded-lg text-[12px] font-medium cursor-pointer border-0"
                      style={{
                        background:
                          detailTab === id ? "var(--pill-active)" : "var(--pill-bg)",
                        color:
                          detailTab === id
                            ? "var(--text-primary)"
                            : "var(--text-secondary)",
                      }}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <button
                type="button"
                onClick={() => void handleExportHtml()}
                disabled={exporting}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                <Download size={14} />
                <span>{exporting ? "正在生成离线网页..." : "导出离线网页版报告 (.html)"}</span>
              </button>
            </header>

            {/* Export Success / Action Toast */}
            {exportRes && (
              <div
                className="mx-7 mt-3 px-4 py-2.5 rounded-xl flex items-center justify-between gap-3 text-[12.5px] shrink-0"
                style={{
                  background: "rgba(16, 185, 129, 0.12)",
                  border: "1px solid rgba(16, 185, 129, 0.28)",
                }}
              >
                <span>
                  已导出 <strong>{exportRes.file_name}</strong>（{(exportRes.size_bytes / 1024).toFixed(0)} KB，含 {exportRes.item_count} 品与 {exportRes.report_count} 份深度报告），可直接发给老板或采购双击打开
                </span>
                <div className="flex items-center gap-2 shrink-0">
                  <button
                    type="button"
                    onClick={() => void api.openLocalPath(exportRes.file_path)}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] font-semibold text-white border-0 cursor-pointer"
                    style={{ background: "var(--accent-emerald)" }}
                  >
                    <FileText size={12} />
                    <span>立即打开</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void api.openLocalPath(exportRes.dir_path)}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] cursor-pointer"
                    style={{
                      background: "var(--card-bg)",
                      border: "1px solid var(--border-subtle)",
                      color: "var(--text-primary)",
                    }}
                  >
                    <FolderOpen size={12} />
                    <span>打开文件夹</span>
                  </button>
                </div>
              </div>
            )}

            {actionToast && (
              <div
                className="mx-7 mt-2 px-3.5 py-2 rounded-xl text-[12px] shrink-0"
                style={{
                  background: "rgba(59, 130, 246, 0.12)",
                  color: "var(--accent-blue)",
                }}
              >
                {actionToast}
              </div>
            )}

            {/* Tab Content */}
            <div className="flex-1 overflow-y-auto px-7 py-4">
              {detailTab === "items" && (
                <div>
                  <div className="flex items-center justify-between mb-3 flex-wrap gap-2">
                    <div className="flex items-center gap-1.5">
                      {[
                        ["all", "全部"],
                        ["main", "主推"],
                        ["early", "提前布局"],
                        ["secondary", "次推"],
                        ["watch", "观察"],
                      ].map(([k, lbl]) => (
                        <button
                          key={k}
                          type="button"
                          onClick={() => setTierFilter(k)}
                          className="px-2.5 py-1 rounded-full text-[11.5px] font-medium border-0 cursor-pointer"
                          style={{
                            background:
                              tierFilter === k
                                ? "var(--accent-blue)"
                                : "var(--pill-bg)",
                            color:
                              tierFilter === k
                                ? "#fff"
                                : "var(--text-secondary)",
                          }}
                        >
                          {lbl}
                        </button>
                      ))}
                    </div>
                    <span className="text-[12px]" style={{ color: "var(--text-muted)" }}>
                      点击任意商品可展开完整详情抽屉（含跨境先例、长尾词与 7 维评分）
                    </span>
                  </div>

                  <div className="glass-l2 rounded-2xl overflow-hidden">
                    <div className="overflow-x-auto">
                      <table className="w-full text-[12.5px] border-collapse">
                        <thead>
                          <tr
                            style={{
                              color: "var(--text-muted)",
                              borderBottom: "1px solid var(--border-subtle)",
                              background: "var(--pill-bg)",
                            }}
                          >
                            <th className="text-left py-2.5 px-3 font-medium">商品</th>
                            <th className="text-left py-2.5 px-2 font-medium">档位 / 分</th>
                            <th className="text-right py-2.5 px-2 font-medium">售价</th>
                            <th className="text-right py-2.5 px-2 font-medium">30天销量</th>
                            <th className="text-right py-2.5 px-2 font-medium">重量</th>
                            <th className="text-right py-2.5 px-2 font-medium">采购上限</th>
                            <th className="text-left py-2.5 px-2 font-medium">当前状态</th>
                            <th className="text-right py-2.5 px-3 font-medium">操作</th>
                          </tr>
                        </thead>
                        <tbody>
                          {filteredItems.map((it) => {
                            const thumb = resolveImageSrc(
                              it.cached_images[0],
                              it.image_urls[0]
                            );
                            return (
                              <tr
                                key={it.product_key}
                                onClick={() => setDrawerItem(it)}
                                className="cursor-pointer transition-colors hover:bg-black/5"
                                style={{ borderBottom: "1px solid var(--border-subtle)" }}
                              >
                                <td className="py-2.5 px-3">
                                  <div className="flex items-center gap-2.5 max-w-[290px]">
                                    {thumb ? (
                                      <img
                                        src={thumb}
                                        alt=""
                                        className="w-10 h-10 rounded-lg object-cover shrink-0 bg-white"
                                      />
                                    ) : (
                                      <div
                                        className="w-10 h-10 rounded-lg shrink-0"
                                        style={{ background: "var(--pill-bg)" }}
                                      />
                                    )}
                                    <div className="min-w-0">
                                      <div className="font-medium truncate">
                                        {it.title_zh || it.title_ru}
                                      </div>
                                      <div
                                        className="text-[11px] truncate"
                                        style={{ color: "var(--text-muted)" }}
                                      >
                                        {it.core_keyword?.ru || it.sku}
                                      </div>
                                    </div>
                                  </div>
                                </td>
                                <td className="py-2.5 px-2 whitespace-nowrap">
                                  <span
                                    className="text-[11px] font-semibold px-2 py-0.5 rounded-full"
                                    style={{
                                      background:
                                        it.tier === "main"
                                          ? "rgba(16, 185, 129, 0.14)"
                                          : it.tier === "early"
                                            ? "rgba(59, 130, 246, 0.14)"
                                            : "var(--pill-bg)",
                                      color:
                                        it.tier === "main"
                                          ? "var(--accent-emerald)"
                                          : it.tier === "early"
                                            ? "var(--accent-blue)"
                                            : "var(--text-secondary)",
                                    }}
                                  >
                                    {TIER_LABELS[it.tier] || it.tier} ·{" "}
                                    {it.total_score.toFixed(1)}
                                  </span>
                                </td>
                                <td className="num text-right py-2.5 px-2 whitespace-nowrap">
                                  {it.price_rub != null
                                    ? `${Math.round(it.price_rub)} ₽`
                                    : "—"}
                                </td>
                                <td className="num text-right py-2.5 px-2 whitespace-nowrap font-medium">
                                  {it.sales_30d != null
                                    ? it.sales_30d.toLocaleString()
                                    : "—"}
                                </td>
                                <td className="num text-right py-2.5 px-2 whitespace-nowrap">
                                  {it.weight_g != null ? `${it.weight_g} g` : "—"}
                                </td>
                                <td
                                  className="num text-right py-2.5 px-2 whitespace-nowrap font-semibold"
                                  style={{
                                    color:
                                      (it.purchase_ceiling_cny ?? 0) > 0
                                        ? "var(--accent-emerald)"
                                        : "var(--accent-red)",
                                  }}
                                >
                                  {it.purchase_ceiling_cny != null
                                    ? `¥${it.purchase_ceiling_cny.toFixed(1)}`
                                    : "—"}
                                </td>
                                <td className="py-2.5 px-2 whitespace-nowrap">
                                  <div className="flex items-center gap-1">
                                    {it.current_decision ? (
                                      <span
                                        className="text-[11px] px-2 py-0.5 rounded-full"
                                        style={{
                                          background: "var(--pill-bg)",
                                          color: "var(--text-secondary)",
                                        }}
                                      >
                                        {DECISION_LABELS[it.current_decision] ||
                                          it.current_decision}
                                      </span>
                                    ) : (
                                      <span
                                        className="text-[11px]"
                                        style={{ color: "var(--text-muted)" }}
                                      >
                                        未处理
                                      </span>
                                    )}
                                    {it.has_research_report && (
                                      <button
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          onJumpToReport(it.product_key);
                                        }}
                                        className="text-[11px] px-2 py-0.5 rounded-full font-semibold border-0 cursor-pointer"
                                        style={{
                                          background: "rgba(16, 185, 129, 0.14)",
                                          color: "var(--accent-emerald)",
                                        }}
                                      >
                                        {it.latest_verdict_label || "看报告"}
                                      </button>
                                    )}
                                  </div>
                                </td>
                                <td
                                  className="py-2.5 px-3 text-right whitespace-nowrap"
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  <div className="inline-flex items-center gap-1">
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void handleQuickAction(
                                          it.product_key,
                                          "research"
                                        )
                                      }
                                      title="发起深度调研"
                                      className="p-1.5 rounded-lg border-0 cursor-pointer"
                                      style={{
                                        background: "var(--pill-bg)",
                                        color: "var(--accent-blue)",
                                      }}
                                    >
                                      <Microscope size={13} />
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void handleQuickAction(
                                          it.product_key,
                                          "candidate"
                                        )
                                      }
                                      title="加入候选池"
                                      className="p-1.5 rounded-lg border-0 cursor-pointer"
                                      style={{
                                        background: "var(--pill-bg)",
                                        color: "var(--accent-emerald)",
                                      }}
                                    >
                                      <Sparkles size={13} />
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void openExternalUrl(
                                          it.ozon_url ||
                                            `https://www.ozon.ru/product/${it.sku}/`
                                        )
                                      }
                                      title="打开 Ozon 原链接"
                                      className="p-1.5 rounded-lg border-0 cursor-pointer"
                                      style={{
                                        background: "var(--pill-bg)",
                                        color: "var(--text-secondary)",
                                      }}
                                    >
                                      <ExternalLink size={13} />
                                    </button>
                                  </div>
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </div>
                </div>
              )}

              {detailTab === "funnel" && (
                <div className="max-w-[960px] flex flex-col gap-5">
                  {detail.funnel && (
                    <section className="glass-l2 rounded-2xl p-5">
                      <h3 className="text-[15px] font-semibold mb-3">
                        三层筛选漏斗（怎么筛出这 {detail.items.length} 个品）
                      </h3>
                      <div className="grid grid-cols-2 md:grid-cols-6 gap-2.5">
                        {[
                          ["命中类目", detail.funnel.categories],
                          ["跨境新链接", detail.funnel.products],
                          ["人工排查", detail.funnel.reviewed],
                          ["保留候选", detail.funnel.candidates],
                          ["查核心词", detail.funnel.keywords_checked],
                          ["最终入选", detail.funnel.selected],
                        ].map(([k, v]) => (
                          <div
                            key={String(k)}
                            className="rounded-xl p-3"
                            style={{ background: "var(--pill-bg)" }}
                          >
                            <div
                              className="text-[11px]"
                              style={{ color: "var(--text-muted)" }}
                            >
                              {k}
                            </div>
                            <div className="num text-[20px] font-bold mt-0.5">
                              {v ?? "—"}
                            </div>
                          </div>
                        ))}
                      </div>
                    </section>
                  )}

                  {detail.notes.length > 0 && (
                    <section className="glass-l2 rounded-2xl p-5">
                      <h3 className="text-[15px] font-semibold mb-2.5">
                        本轮时间窗口判断与选品备注
                      </h3>
                      <ul className="flex flex-col gap-2 text-[13px] leading-relaxed pl-4 list-disc">
                        {detail.notes.map((n, i) => (
                          <li key={i} style={{ color: "var(--text-secondary)" }}>
                            {n}
                          </li>
                        ))}
                      </ul>
                    </section>
                  )}

                  {detail.rejected_hot.length > 0 && (
                    <section className="glass-l2 rounded-2xl p-5">
                      <h3 className="text-[15px] font-semibold mb-3">
                        已否决的高风险热门品（避坑参考）
                      </h3>
                      <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                        {detail.rejected_hot.map((r, i) => (
                          <div
                            key={i}
                            className="rounded-xl p-3.5"
                            style={{
                              background: "var(--pill-bg)",
                              borderLeft: "3px solid var(--accent-red)",
                            }}
                          >
                            <div className="text-[13.5px] font-semibold mb-1">
                              {r.category}
                            </div>
                            <div
                              className="text-[12px] mb-1"
                              style={{ color: "var(--text-muted)" }}
                            >
                              {r.evidence}
                            </div>
                            <div className="text-[12.5px]">{r.reason}</div>
                          </div>
                        ))}
                      </div>
                    </section>
                  )}

                  <section className="glass-l2 rounded-2xl p-5">
                    <h3 className="text-[14.5px] font-semibold mb-2">
                      7 维评分与分档规则说明
                    </h3>
                    <p
                      className="text-[12.5px] leading-relaxed"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      权重分配：需求规模 15%、增长趋势 15%、竞争空间 20%、先例验证 20%、售后风险 15%、时间窗口 10%、物流合规 5%（满分 5.0）。
                      分档顺序：下一个季节节点的品归入「提前布局」；至少 3 个跨境新链接已跑出的归入「主推」；其余总分 ≥ 3.5 的归入「次推」；其余为「观察」。采购价上限 ≤ 0 时自动降级并标明利润不足。
                    </p>
                  </section>
                </div>
              )}

              {detailTab === "insight" && (
                <div className="max-w-[1120px]">
                  <MarketInsightPanel
                    insight={detail.insight}
                    runDate={detail.run_date}
                    products={detail.items}
                    onJumpToProduct={(pk) => {
                      const found = detail.items.find((x) => x.product_key === pk);
                      if (found) setDrawerItem(found);
                    }}
                  />
                </div>
              )}
            </div>
          </>
        )}
      </div>

      {/* Reusable Full Detail Drawer */}
      <ProductDetailDrawer
        item={drawerItem}
        open={!!drawerItem}
        onClose={() => setDrawerItem(null)}
        onQuickAction={handleQuickAction}
        onJumpToReport={(pk) => {
          setDrawerItem(null);
          onJumpToReport(pk);
        }}
      />
    </div>
  );
};
