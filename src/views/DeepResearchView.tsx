import React, { useEffect, useMemo, useState } from "react";
import {
  ArrowUpToLine,
  XCircle,
  RotateCcw,
  RefreshCw,
  Package,
  Microscope,
  AlertTriangle,
  BarChart3,
  Copy,
  Check,
  ExternalLink,
  ClipboardList,
  BatteryCharging,
  CalendarClock,
  FileText,
} from "lucide-react";
import {
  CONFIDENCE_LABELS,
  type EconomicsConfig,
  type ExploreCardItem,
  type ResearchReportView,
  type ResearchTaskView,
} from "../types/api";
import { api, openExternalUrl } from "../lib/tauri";
import { EconomicsCalculator } from "../components/EconomicsCalculator";

interface DeepResearchViewProps {
  tasks: ResearchTaskView[];
  latestReports: ResearchReportView[];
  products: ExploreCardItem[];
  economics: EconomicsConfig;
  focusProductKey?: string | null;
  onClearFocus?: () => void;
  onRefresh: () => Promise<void>;
  onBoost: (taskId: string) => Promise<void>;
  onCancel: (taskId: string) => Promise<void>;
  onRetry: (taskId: string) => Promise<void>;
  onRerun: (productKey: string) => Promise<void>;
}

const VERDICT_STYLE: Record<string, { bg: string; color: string }> = {
  go: { bg: "rgba(16, 185, 129, 0.14)", color: "#10b981" },
  try: { bg: "rgba(59, 130, 246, 0.14)", color: "#3b82f6" },
  watch: { bg: "rgba(245, 158, 11, 0.14)", color: "#f59e0b" },
  no: { bg: "rgba(239, 68, 68, 0.14)", color: "#ef4444" },
};

const STEP_LABELS: Record<string, string> = {
  prepare: "准备历史与背景",
  benchmark: "分析标杆 Top 100",
  lifecycle: "分析 24 个月趋势",
  inventory: "检索店小秘货盘",
  economics: "核算成本与定价",
};

interface InteractiveTrendProps {
  points: [string, number][];
}

const InteractiveTrendChart: React.FC<InteractiveTrendProps> = ({ points }) => {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  if (!points.length) {
    return (
      <div
        className="rounded-xl p-4 text-[12px] text-center"
        style={{ background: "var(--pill-bg)", color: "var(--text-muted)" }}
      >
        暂无 24 个月搜索曲线数据
      </div>
    );
  }

  const values = points.map((p) => Number(p[1]) || 0);
  const maxV = Math.max(...values, 1);
  const minV = Math.min(...values);
  const peakIdx = values.indexOf(maxV);
  const troughIdx = values.indexOf(minV);

  const W = 620;
  const H = 148;
  const padL = 36;
  const padR = 16;
  const padT = 18;
  const padB = 26;
  const innerW = W - padL - padR;
  const innerH = H - padT - padB;

  const coords = values.map((v, i) => {
    const x =
      padL + (values.length === 1 ? innerW / 2 : (i / (values.length - 1)) * innerW);
    const y = padT + (1 - v / maxV) * innerH;
    return { x, y, month: points[i][0], val: v };
  });

  const linePath = coords
    .map((c, i) => `${i === 0 ? "M" : "L"}${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
    .join(" ");
  const areaPath = `${linePath} L${coords[coords.length - 1].x.toFixed(1)} ${(
    padT + innerH
  ).toFixed(1)} L${coords[0].x.toFixed(1)} ${(padT + innerH).toFixed(1)} Z`;

  const activePt = hoverIdx != null ? coords[hoverIdx] : null;
  const tickIndices = Array.from(
    new Set([0, Math.floor((coords.length - 1) / 2), coords.length - 1])
  );

  return (
    <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
      <div className="flex items-center justify-between text-[11.5px] mb-1.5">
        <span style={{ color: "var(--text-muted)" }}>
          月搜索量曲线（单位：千次/月 · 悬停查看具体月份）
        </span>
        <span className="num font-semibold" style={{ color: "var(--accent-blue)" }}>
          {activePt
            ? `${activePt.month}：${activePt.val.toFixed(1)}k`
            : `峰值 ${coords[peakIdx].month} (${maxV.toFixed(1)}k) · 谷值 ${coords[troughIdx].month} (${minV.toFixed(1)}k)`}
        </span>
      </div>
      <svg
        viewBox={`0 0 ${W} ${H}`}
        className="w-full h-[148px] block select-none"
        onMouseLeave={() => setHoverIdx(null)}
      >
        {/* Horizontal Y gridlines */}
        {[0, 0.5, 1].map((ratio, idx) => {
          const y = padT + (1 - ratio) * innerH;
          const label = `${(maxV * ratio).toFixed(0)}k`;
          return (
            <g key={idx}>
              <line
                x1={padL}
                x2={W - padR}
                y1={y}
                y2={y}
                stroke="currentColor"
                strokeOpacity={0.1}
                strokeDasharray="3 3"
              />
              <text
                x={padL - 6}
                y={y + 3}
                textAnchor="end"
                fontSize={10}
                fill="currentColor"
                opacity={0.55}
              >
                {label}
              </text>
            </g>
          );
        })}

        <path d={areaPath} fill="rgba(59, 130, 246, 0.14)" />
        <path
          d={linePath}
          fill="none"
          stroke="var(--accent-blue)"
          strokeWidth={2.2}
        />

        {/* Peak & Latest highlight dots */}
        <circle
          cx={coords[peakIdx].x}
          cy={coords[peakIdx].y}
          r={3.5}
          fill="var(--accent-emerald)"
        />
        <circle
          cx={coords[coords.length - 1].x}
          cy={coords[coords.length - 1].y}
          r={3.5}
          fill="var(--accent-blue)"
        />

        {/* Hover vertical indicator */}
        {activePt && (
          <g>
            <line
              x1={activePt.x}
              x2={activePt.x}
              y1={padT}
              y2={padT + innerH}
              stroke="var(--accent-blue)"
              strokeOpacity={0.45}
              strokeDasharray="2 2"
            />
            <circle
              cx={activePt.x}
              cy={activePt.y}
              r={5}
              fill="var(--accent-blue)"
              stroke="#fff"
              strokeWidth={1.5}
            />
          </g>
        )}

        {/* X-axis labels */}
        {tickIndices.map((ti) => (
          <text
            key={ti}
            x={coords[ti].x}
            y={H - 6}
            textAnchor={
              ti === 0 ? "start" : ti === coords.length - 1 ? "end" : "middle"
            }
            fontSize={10.5}
            fill="currentColor"
            opacity={0.6}
          >
            {coords[ti].month}
          </text>
        ))}

        {/* Invisible hover hit targets */}
        {coords.map((c, idx) => {
          const stepW = innerW / Math.max(1, coords.length - 1);
          return (
            <rect
              key={idx}
              x={c.x - stepW / 2}
              y={padT}
              width={Math.max(12, stepW)}
              height={innerH}
              fill="transparent"
              onMouseEnter={() => setHoverIdx(idx)}
            />
          );
        })}
      </svg>
    </div>
  );
};

export const DeepResearchView: React.FC<DeepResearchViewProps> = ({
  tasks,
  latestReports,
  products,
  economics,
  focusProductKey,
  onClearFocus,
  onBoost,
  onCancel,
  onRetry,
  onRerun,
}) => {
  // "__overview__" shows the multi-product horizontal comparison table!
  const [selectedId, setSelectedId] = useState<string>(
    latestReports.length > 0 ? "__overview__" : tasks[0]?.task_id ?? "__overview__"
  );
  const [reports, setReports] = useState<ResearchReportView[]>([]);
  const [selectedReportId, setSelectedReportId] = useState<string | null>(null);
  const [loadingReports, setLoadingReports] = useState(false);
  const [showMarkdown, setShowMarkdown] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const productNameByKey = useMemo(() => {
    const map = new Map<string, string>();
    products.forEach((p) => map.set(p.product_key, p.title_zh || p.title_ru));
    tasks.forEach((t) => {
      if (!map.has(t.product_key)) map.set(t.product_key, t.title_zh || t.title_ru);
    });
    return map;
  }, [products, tasks]);

  useEffect(() => {
    if (!focusProductKey) return;
    const matchTask = tasks.find((t) => t.product_key === focusProductKey);
    if (matchTask) {
      setSelectedId(matchTask.task_id);
    }
    onClearFocus?.();
  }, [focusProductKey, tasks, onClearFocus]);

  const isOverview = selectedId === "__overview__";
  const selectedTask = isOverview
    ? null
    : tasks.find((t) => t.task_id === selectedId) ?? tasks[0] ?? null;

  useEffect(() => {
    if (!selectedTask) {
      setReports([]);
      return;
    }
    setLoadingReports(true);
    setShowMarkdown(false);
    api
      .listReportsForProduct(selectedTask.product_key)
      .then((list) => {
        setReports(list);
        const firstFormal = list.find((r) => !r.is_orphan_draft) ?? list[0] ?? null;
        setSelectedReportId(firstFormal?.report_id ?? null);
      })
      .catch(() => setReports([]))
      .finally(() => setLoadingReports(false));
  }, [selectedTask?.product_key, selectedTask?.status]);

  const formalReports = reports.filter((r) => !r.is_orphan_draft);
  const orphanDrafts = reports.filter((r) => r.is_orphan_draft);
  const activeReport =
    reports.find((r) => r.report_id === selectedReportId) ??
    formalReports[0] ??
    null;

  const repData = (activeReport?.report ?? {}) as Record<string, any>;
  const trend24m: [string, number][] = Array.isArray(repData.lifecycle?.trend_24m)
    ? repData.lifecycle.trend_24m
    : [];
  const invMatches: any[] = Array.isArray(repData.inventory_match)
    ? repData.inventory_match
    : [];
  const compareRows: any[][] = Array.isArray(repData.why_it_sells?.compare)
    ? repData.why_it_sells.compare
    : [];
  const titleWords: any[][] = Array.isArray(repData.why_it_sells?.title_words)
    ? repData.why_it_sells.title_words
    : [];
  const cbExamples: any[] = Array.isArray(
    repData.why_it_sells?.cross_border?.examples
  )
    ? repData.why_it_sells.cross_border.examples
    : [];
  const priceBands: [number, number][] = Array.isArray(repData.pricing?.bands)
    ? repData.pricing.bands
    : [];
  const sources: any[] = Array.isArray(repData.sources) ? repData.sources : [];

  const copyText = async (key: string, text: string) => {
    await navigator.clipboard.writeText(text);
    setCopiedKey(key);
    window.setTimeout(() => setCopiedKey(null), 1800);
  };

  const buildHandoffBrief = () => {
    const title = selectedTask?.title_zh || selectedTask?.title_ru || "";
    const li = repData.listing || {};
    const st = repData.stocking || {};
    const ec = repData.economics || {};
    const pr = repData.pricing || {};
    return [
      `【Ozon 采购 + 美工上架交接单】${title}`,
      `结论：${activeReport?.verdict_label || ""}｜${activeReport?.one_liner || ""}`,
      `建议售价：${pr.advice || (ec.price_rub ? ec.price_rub + " ₽" : "—")}`,
      `采购价上限：现款 ¥${ec.purchase_ceiling_cny ?? "—"} / 卡线方案 ¥${ec.line_scenario?.purchase_ceiling_cny ?? "—"}`,
      `首批备货：${st.first_batch || "—"}（补货周期：${st.reorder_cycle || "—"}）`,
      st.stop_date ? `季节停补日期：${st.stop_date}` : null,
      st.battery_note ? `带电物流提醒：${st.battery_note}` : null,
      `俄语标题：${li.title_ru || "—"}`,
      `中文对照：${li.title_zh || "—"}`,
      `必写卖点：${(li.must_have_points || []).join("；")}`,
      `主图拍摄要点：${(li.main_image_points || []).join("；")}`,
    ]
      .filter(Boolean)
      .join("\n");
  };

  const openReportByProductKey = (pk: string) => {
    const t = tasks.find((x) => x.product_key === pk);
    if (t) {
      setSelectedId(t.task_id);
    }
  };

  return (
    <div className="flex-1 flex overflow-hidden">
      {/* Left 276px Task Queue */}
      <aside
        className="glass-l1 w-[276px] shrink-0 p-3.5 flex flex-col gap-2 overflow-y-auto"
        style={{ borderRight: "1px solid var(--border-subtle)" }}
      >
        <div
          className="text-[11.5px] font-semibold px-1.5 py-1 leading-snug"
          style={{ color: "var(--text-muted)" }}
        >
          深度调研队列（按顺序逐个分析，防 Seerfar 顶号）
        </div>

        {/* Pinned Top Item: Multi-Product Comparison Overview */}
        <button
          type="button"
          onClick={() => setSelectedId("__overview__")}
          className="flex items-center justify-between rounded-xl px-3 py-2.5 text-left cursor-pointer border-0 transition-all"
          style={{
            background: isOverview ? "var(--card-bg)" : "var(--pill-bg)",
            border: isOverview
              ? "1px solid var(--accent-blue)"
              : "1px solid transparent",
            color: "var(--text-primary)",
          }}
        >
          <span className="inline-flex items-center gap-2 text-[13px] font-semibold">
            <BarChart3 size={15} style={{ color: "var(--accent-blue)" }} />
            <span>全部已调研对比</span>
          </span>
          <span
            className="num text-[11px] px-1.5 py-0.5 rounded-full font-semibold"
            style={{
              background: "rgba(59, 130, 246, 0.14)",
              color: "var(--accent-blue)",
            }}
          >
            {latestReports.length}
          </span>
        </button>

        <div
          className="my-0.5"
          style={{ borderTop: "1px solid var(--border-subtle)" }}
        />

        {tasks.length === 0 ? (
          <div
            className="rounded-xl p-4 text-[12.5px] text-center mt-2"
            style={{ background: "var(--pill-bg)", color: "var(--text-muted)" }}
          >
            暂无调研任务。在「今日选品」按 <span className="kbd">3</span> 可加入深度调研。
          </div>
        ) : (
          tasks.map((t) => {
            const isSelected = !isOverview && selectedTask?.task_id === t.task_id;
            const dotColor =
              t.status === "running"
                ? "var(--accent-blue)"
                : t.status === "completed"
                  ? "var(--accent-emerald)"
                  : t.status === "failed"
                    ? "var(--accent-red)"
                    : "var(--text-muted)";

            return (
              <div
                key={t.task_id}
                onClick={() => setSelectedId(t.task_id)}
                className="group rounded-xl p-3 cursor-pointer transition-all"
                style={{
                  background: isSelected ? "var(--card-bg)" : "transparent",
                  border: isSelected
                    ? "1px solid var(--border-glass)"
                    : "1px solid transparent",
                  boxShadow: isSelected
                    ? "0 4px 16px rgba(15, 23, 42, 0.05)"
                    : "none",
                }}
              >
                <div className="flex items-center gap-2 text-[13px] font-medium mb-1">
                  <span
                    className="w-2 h-2 rounded-full shrink-0"
                    style={{
                      background: dotColor,
                      boxShadow:
                        t.status === "running"
                          ? "0 0 0 3px rgba(59, 130, 246, 0.22)"
                          : "none",
                    }}
                  />
                  <span className="truncate">{t.title_zh || t.title_ru}</span>
                </div>

                <div
                  className="text-[11.5px] pl-4 num"
                  style={{ color: "var(--text-muted)" }}
                >
                  {t.status === "running" &&
                    `分析中 · ${STEP_LABELS[t.step || ""] || t.step || "准备中"} (${t.progress_pct}%)`}
                  {t.status === "queued" && `排队等待 · 优先级 ${t.priority}`}
                  {t.status === "completed" &&
                    `已完成 · ${t.latest_verdict_label ?? "查看报告"}`}
                  {t.status === "failed" && `未完成 · 已重试 ${t.attempts}/3`}
                  {t.status === "canceled" && "已取消"}
                </div>

                {t.status === "running" && (
                  <div
                    className="mt-2 ml-4 h-[3px] rounded-full overflow-hidden"
                    style={{ background: "var(--bar-track)" }}
                  >
                    <div
                      className="h-full rounded-full transition-all duration-300"
                      style={{
                        width: `${Math.max(8, t.progress_pct)}%`,
                        background: "var(--accent-blue)",
                      }}
                    />
                  </div>
                )}

                <div className="flex items-center gap-1.5 pl-4 mt-2 opacity-0 group-hover:opacity-100 transition-opacity">
                  {t.status === "queued" && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void onBoost(t.task_id);
                      }}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] cursor-pointer"
                      style={{
                        background: "var(--pill-active)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      <ArrowUpToLine size={11} />
                      <span>置顶优先</span>
                    </button>
                  )}
                  {(t.status === "queued" || t.status === "running") && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void onCancel(t.task_id);
                      }}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-red)",
                      }}
                    >
                      <XCircle size={11} />
                      <span>取消</span>
                    </button>
                  )}
                  {(t.status === "failed" || t.status === "canceled") && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void onRetry(t.task_id);
                      }}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] cursor-pointer"
                      style={{
                        background: "var(--pill-active)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      <RotateCcw size={11} />
                      <span>重新排队</span>
                    </button>
                  )}
                </div>
              </div>
            );
          })
        )}
      </aside>

      {/* Right Decision Workbench Canvas */}
      <div className="flex-1 overflow-y-auto px-7 py-6">
        {isOverview ? (
          /* ==================== MULTI-PRODUCT COMPARISON OVERVIEW ==================== */
          <div className="max-w-[1120px] mx-auto flex flex-col gap-5">
            <div className="glass-l2 rounded-2xl p-6">
              <h1 className="text-[19px] font-bold mb-1">
                深度调研多品横评总览（共 {latestReports.length} 个已完成）
              </h1>
              <p
                className="text-[13px]"
                style={{ color: "var(--text-secondary)" }}
              >
                按「做 → 小批量试 → 观察 → 不建议」排列，一屏横向对比售价、现款/卡线采购上限、店小秘货盘匹配与首批建议；点击任意商品行进入完整单品报告与实时拿货试算器。
              </p>

              {/* Quick verdict counters */}
              <div className="grid grid-cols-2 md:grid-cols-4 gap-3 mt-4">
                {(
                  [
                    ["go", "建议做"],
                    ["try", "小批量试"],
                    ["watch", "继续观察"],
                    ["no", "不建议直发"],
                  ] as const
                ).map(([v, label]) => {
                  const cnt = latestReports.filter((r) => r.verdict === v).length;
                  const st = VERDICT_STYLE[v];
                  return (
                    <div
                      key={v}
                      className="rounded-xl px-4 py-3"
                      style={{ background: st.bg }}
                    >
                      <div className="text-[11.5px]" style={{ color: st.color }}>
                        {label}
                      </div>
                      <div
                        className="num text-[22px] font-bold mt-0.5"
                        style={{ color: st.color }}
                      >
                        {cnt} 品
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            {latestReports.length === 0 ? (
              <div className="glass-l2 rounded-2xl p-10 text-center">
                <Microscope
                  size={30}
                  className="mx-auto mb-2.5"
                  style={{ color: "var(--text-muted)" }}
                />
                <p className="text-[13.5px]" style={{ color: "var(--text-secondary)" }}>
                  尚无已完成的深度调研报告，请从「今日选品」挑选意向商品发起深度调研。
                </p>
              </div>
            ) : (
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
                        <th className="text-left py-2.5 px-3.5 font-medium">商品</th>
                        <th className="text-left py-2.5 px-2.5 font-medium">结论</th>
                        <th className="text-left py-2.5 px-2.5 font-medium">生命周期</th>
                        <th className="text-right py-2.5 px-2.5 font-medium">标杆价 / 重量</th>
                        <th className="text-right py-2.5 px-2.5 font-medium">采购上限（现款 → 卡线）</th>
                        <th className="text-left py-2.5 px-2.5 font-medium">店小秘货盘</th>
                        <th className="text-left py-2.5 px-2.5 font-medium">首批建议</th>
                        <th className="text-left py-2.5 px-3.5 font-medium">最关键判断</th>
                      </tr>
                    </thead>
                    <tbody>
                      {latestReports.map((r) => {
                        const d = (r.report || {}) as Record<string, any>;
                        const vs = VERDICT_STYLE[r.verdict] ?? VERDICT_STYLE.watch;
                        const name =
                          productNameByKey.get(r.product_key) ||
                          d.segment?.keyword_zh ||
                          r.product_key;
                        const invN = Array.isArray(d.inventory_match)
                          ? d.inventory_match.length
                          : 0;
                        const curCeil = d.economics?.purchase_ceiling_cny;
                        const lineCeil =
                          d.economics?.line_scenario?.purchase_ceiling_cny;
                        return (
                          <tr
                            key={r.report_id}
                            onClick={() => openReportByProductKey(r.product_key)}
                            className="cursor-pointer transition-colors hover:bg-black/5"
                            style={{ borderBottom: "1px solid var(--border-subtle)" }}
                          >
                            <td className="py-3 px-3.5 font-semibold max-w-[180px]">
                              <div className="truncate">{name}</div>
                              <div
                                className="text-[11px] font-normal truncate"
                                style={{ color: "var(--text-muted)" }}
                              >
                                {d.segment?.keyword_ru || ""}
                              </div>
                            </td>
                            <td className="py-3 px-2.5 whitespace-nowrap">
                              <span
                                className="px-2.5 py-0.5 rounded-full text-[11.5px] font-bold"
                                style={{ background: vs.bg, color: vs.color }}
                              >
                                {r.verdict_label}
                              </span>
                            </td>
                            <td className="py-3 px-2.5 whitespace-nowrap">
                              {d.lifecycle?.stage_label || "—"}
                              {d.lifecycle?.yoy_pct != null && (
                                <span
                                  className="num text-[11px] ml-1"
                                  style={{
                                    color:
                                      d.lifecycle.yoy_pct >= 0
                                        ? "var(--accent-emerald)"
                                        : "var(--accent-red)",
                                  }}
                                >
                                  ({d.lifecycle.yoy_pct > 0 ? "+" : ""}
                                  {d.lifecycle.yoy_pct}%)
                                </span>
                              )}
                            </td>
                            <td className="num text-right py-3 px-2.5 whitespace-nowrap">
                              {d.economics?.price_rub != null
                                ? `${Math.round(d.economics.price_rub)} ₽`
                                : "—"}
                              <div
                                className="text-[11px]"
                                style={{ color: "var(--text-muted)" }}
                              >
                                {d.economics?.weight_g != null
                                  ? `${d.economics.weight_g} g`
                                  : "—"}
                              </div>
                            </td>
                            <td className="num text-right py-3 px-2.5 whitespace-nowrap font-semibold">
                              <span
                                style={{
                                  color:
                                    (curCeil ?? 0) > 0
                                      ? "var(--text-primary)"
                                      : "var(--accent-red)",
                                }}
                              >
                                {curCeil != null ? `¥${Number(curCeil).toFixed(1)}` : "—"}
                              </span>
                              {lineCeil != null && (
                                <span style={{ color: "var(--accent-emerald)" }}>
                                  {" "}
                                  → ¥{Number(lineCeil).toFixed(1)}
                                </span>
                              )}
                            </td>
                            <td className="py-3 px-2.5 whitespace-nowrap">
                              {invN > 0 ? (
                                <span
                                  className="px-2 py-0.5 rounded-full text-[11px] font-semibold"
                                  style={{
                                    background: "rgba(16, 185, 129, 0.14)",
                                    color: "var(--accent-emerald)",
                                  }}
                                >
                                  命中 {invN} 款
                                </span>
                              ) : (
                                <span
                                  className="text-[11.5px]"
                                  style={{ color: "var(--text-muted)" }}
                                >
                                  暂无同款
                                </span>
                              )}
                            </td>
                            <td className="py-3 px-2.5 max-w-[140px] truncate">
                              {d.stocking?.first_batch || "—"}
                            </td>
                            <td
                              className="py-3 px-3.5 max-w-[260px] text-[12px]"
                              style={{ color: "var(--text-secondary)" }}
                            >
                              <div className="line-clamp-2">{r.one_liner}</div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </div>
        ) : !selectedTask ? (
          <div className="h-full flex flex-col items-center justify-center text-center max-w-[420px] mx-auto">
            <Microscope
              size={34}
              strokeWidth={1.3}
              className="mb-3"
              style={{ color: "var(--text-muted)" }}
            />
            <h2 className="text-[16px] font-semibold mb-1.5">深度调研决策工作台</h2>
            <p className="text-[13px]" style={{ color: "var(--text-secondary)" }}>
              点击左侧「全部已调研对比」或任意商品，查看标杆拆解、24 个月趋势曲线、店小秘货盘匹配与实时成本试算器。
            </p>
          </div>
        ) : loadingReports ? (
          <div
            className="max-w-[920px] mx-auto text-[13px]"
            style={{ color: "var(--text-muted)" }}
          >
            正在载入深度调研报告...
          </div>
        ) : !activeReport ? (
          <div className="max-w-[700px] mx-auto glass-l2 rounded-2xl p-8 text-center">
            <h2 className="text-[17px] font-semibold mb-2">
              {selectedTask.title_zh || selectedTask.title_ru}
            </h2>
            <p
              className="text-[13px] mb-4"
              style={{ color: "var(--text-secondary)" }}
            >
              {selectedTask.status === "running"
                ? `正在自动分析中：${STEP_LABELS[selectedTask.step || ""] || selectedTask.step || "准备中"}（${selectedTask.progress_pct}%）`
                : selectedTask.status === "queued"
                  ? "任务正在排队中，系统每 10 分钟会自动领取分析。如需插队，可在左侧点击「置顶优先」。"
                  : selectedTask.last_error || "尚未生成调研报告。"}
            </p>
            {selectedTask.status === "failed" && (
              <button
                type="button"
                onClick={() => void onRetry(selectedTask.task_id)}
                className="px-4 py-2 rounded-xl text-[13px] font-medium text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                重新排队分析
              </button>
            )}
          </div>
        ) : (
          /* ==================== SINGLE-PRODUCT FULL 8-SECTION WORKBENCH ==================== */
          <div className="max-w-[960px] mx-auto flex flex-col gap-5 pb-10">
            {/* Top Toolbar */}
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex items-center gap-1.5 flex-wrap">
                {formalReports.map((r) => (
                  <button
                    key={r.report_id}
                    type="button"
                    onClick={() => setSelectedReportId(r.report_id)}
                    className="px-2.5 py-1 rounded-full text-[11.5px] font-medium border-0 cursor-pointer"
                    style={{
                      background:
                        activeReport.report_id === r.report_id
                          ? "var(--accent-blue)"
                          : "var(--pill-bg)",
                      color:
                        activeReport.report_id === r.report_id
                          ? "#fff"
                          : "var(--text-secondary)",
                    }}
                  >
                    第 {r.version} 版 · {r.created_at.slice(0, 10)}
                  </button>
                ))}
                {orphanDrafts.map((r) => (
                  <button
                    key={r.report_id}
                    type="button"
                    onClick={() => setSelectedReportId(r.report_id)}
                    className="px-2.5 py-1 rounded-full text-[11.5px] border-0 cursor-pointer"
                    style={{
                      background: "rgba(245, 158, 11, 0.14)",
                      color: "var(--accent-amber)",
                    }}
                  >
                    超时补交参考版（不影响正式报告）
                  </button>
                ))}
              </div>

              <div className="flex items-center gap-1.5 flex-wrap">
                <button
                  type="button"
                  onClick={() => setShowMarkdown((v) => !v)}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl text-[12px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  <FileText size={12} />
                  <span>{showMarkdown ? "返回可视化报告" : "查看文字版全文"}</span>
                </button>
                <button
                  type="button"
                  onClick={() => void copyText("handoff", buildHandoffBrief())}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl text-[12px] font-medium cursor-pointer border-0"
                  style={{
                    background: "rgba(16, 185, 129, 0.14)",
                    color: "var(--accent-emerald)",
                  }}
                >
                  {copiedKey === "handoff" ? <Check size={12} /> : <ClipboardList size={12} />}
                  <span>
                    {copiedKey === "handoff" ? "已复制交接单" : "复制采购+美工交接单"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => void copyText("md", activeReport.markdown)}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl text-[12px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {copiedKey === "md" ? <Check size={12} /> : <Copy size={12} />}
                  <span>{copiedKey === "md" ? "已复制" : "复制全文"}</span>
                </button>
                <button
                  type="button"
                  onClick={() => void onRerun(selectedTask.product_key)}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl text-[12px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <RefreshCw size={12} />
                  <span>重新调研</span>
                </button>
              </div>
            </div>

            {showMarkdown ? (
              <div className="glass-l2 rounded-2xl p-6">
                <pre
                  className="whitespace-pre-wrap text-[13px] leading-relaxed font-sans"
                  style={{ color: "var(--text-primary)" }}
                >
                  {activeReport.markdown}
                </pre>
              </div>
            ) : (
              <>
                {/* ① Verdict & Core KPIs */}
                <section className="glass-l2 rounded-2xl p-6">
                  <div className="flex items-start justify-between gap-4 flex-wrap mb-3">
                    <div>
                      <div className="flex items-center gap-2 flex-wrap mb-1.5">
                        <span
                          className="px-3 py-1 rounded-full text-[12.5px] font-bold"
                          style={{
                            background: (
                              VERDICT_STYLE[activeReport.verdict] ??
                              VERDICT_STYLE.watch
                            ).bg,
                            color: (
                              VERDICT_STYLE[activeReport.verdict] ??
                              VERDICT_STYLE.watch
                            ).color,
                          }}
                        >
                          结论：{activeReport.verdict_label}
                        </span>
                        {repData.lifecycle?.stage_label && (
                          <span
                            className="px-2.5 py-1 rounded-full text-[11.5px] font-medium"
                            style={{
                              background: "var(--pill-bg)",
                              color: "var(--text-secondary)",
                            }}
                          >
                            {repData.lifecycle.stage_label} · 把握度：
                            {CONFIDENCE_LABELS[repData.lifecycle.confidence] ||
                              repData.lifecycle.confidence ||
                              "中"}
                          </span>
                        )}
                      </div>
                      <h1 className="text-[20px] font-bold leading-snug">
                        {selectedTask.title_zh || selectedTask.title_ru}
                      </h1>
                    </div>
                    <button
                      type="button"
                      onClick={() =>
                        void openExternalUrl(
                          `https://www.ozon.ru/product/${selectedTask.sku}/`
                        )
                      }
                      className="inline-flex items-center gap-1 px-3 py-1.5 rounded-xl text-[12px] cursor-pointer shrink-0"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      <span>打开标杆 Ozon 商品页</span>
                      <ExternalLink size={12} />
                    </button>
                  </div>

                  <p className="text-[14px] leading-relaxed font-medium mb-4">
                    {activeReport.one_liner}
                  </p>

                  <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
                    <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        测算基准售价
                      </div>
                      <div className="num text-[18px] font-bold mt-0.5">
                        {repData.economics?.price_rub != null
                          ? `${Math.round(repData.economics.price_rub)} ₽`
                          : "—"}
                      </div>
                    </div>
                    <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        现款采购上限
                      </div>
                      <div
                        className="num text-[18px] font-bold mt-0.5"
                        style={{
                          color:
                            (repData.economics?.purchase_ceiling_cny ?? 0) > 0
                              ? "var(--accent-emerald)"
                              : "var(--accent-red)",
                        }}
                      >
                        {repData.economics?.purchase_ceiling_cny != null
                          ? `¥${Number(repData.economics.purchase_ceiling_cny).toFixed(1)}`
                          : "—"}
                      </div>
                    </div>
                    <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        卡线后采购上限
                      </div>
                      <div
                        className="num text-[18px] font-bold mt-0.5"
                        style={{ color: "var(--accent-emerald)" }}
                      >
                        {repData.economics?.line_scenario?.purchase_ceiling_cny != null
                          ? `¥${Number(
                              repData.economics.line_scenario.purchase_ceiling_cny
                            ).toFixed(1)}`
                          : "—"}
                      </div>
                    </div>
                    <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        按参考拿货价预估净利
                      </div>
                      <div className="num text-[18px] font-bold mt-0.5">
                        {repData.economics?.est_margin_pct_at_reference != null
                          ? `${repData.economics.est_margin_pct_at_reference}%`
                          : "—"}
                      </div>
                    </div>
                  </div>
                </section>

                {/* ② Full Dianxiaomi Inventory Match List */}
                <section className="glass-l2 rounded-2xl p-5">
                  <div className="flex items-center gap-2 mb-3">
                    <Package size={16} style={{ color: "var(--accent-emerald)" }} />
                    <h2 className="text-[15px] font-semibold">
                      店小秘自有货盘匹配（共 {invMatches.length} 条）
                    </h2>
                  </div>
                  {invMatches.length === 0 ? (
                    <div
                      className="rounded-xl px-4 py-3 text-[12.5px]"
                      style={{
                        background: "var(--pill-bg)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      自有货盘暂无同款，需外部采购开发（已在店小秘商品库中按中文/俄语/英文多语核查）。
                    </div>
                  ) : (
                    <div className="flex flex-col gap-2.5">
                      {invMatches.map((m, idx) => (
                        <div
                          key={m.sku_code || idx}
                          className="rounded-xl p-3.5 flex items-start gap-3.5"
                          style={{
                            background: "rgba(16, 185, 129, 0.08)",
                            border: "1px solid rgba(16, 185, 129, 0.24)",
                          }}
                        >
                          {m.image_url && (
                            <img
                              src={m.image_url}
                              alt={m.name_cn}
                              className="w-16 h-16 rounded-lg object-cover shrink-0 bg-white"
                            />
                          )}
                          <div className="flex-1 min-w-0">
                            <div className="flex items-center gap-2 flex-wrap mb-1">
                              <span className="num text-[13px] font-bold">
                                {m.sku_code}
                              </span>
                              <span
                                className="px-2 py-0.5 rounded-full text-[11px] font-semibold text-white"
                                style={{ background: "var(--accent-emerald)" }}
                              >
                                {m.suggestion}
                              </span>
                              <span
                                className="num text-[11.5px]"
                                style={{ color: "var(--text-secondary)" }}
                              >
                                可用库存 {m.available_stock ?? 0} · 参考价{" "}
                                {m.reference_price_cny != null
                                  ? `¥${m.reference_price_cny}`
                                  : "—"}{" "}
                                · 重量 {m.weight_g != null ? `${m.weight_g} g` : "—"}
                              </span>
                            </div>
                            <div className="text-[12.5px] font-medium mb-0.5">
                              {m.name_cn}
                            </div>
                            <div
                              className="text-[12px] leading-relaxed"
                              style={{ color: "var(--text-secondary)" }}
                            >
                              {m.reason}
                            </div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </section>

                {/* ③ Interactive 24-Month Search Trend + Lifecycle Evidence */}
                <section className="glass-l2 rounded-2xl p-5">
                  <div className="flex items-center justify-between flex-wrap gap-2 mb-3">
                    <h2 className="text-[15px] font-semibold">
                      生命周期判断与近 24 个月需求曲线
                    </h2>
                    <div className="flex items-center gap-2 text-[12px]">
                      {repData.lifecycle?.yoy_pct != null && (
                        <span
                          className="num font-semibold px-2.5 py-0.5 rounded-full"
                          style={{
                            background:
                              repData.lifecycle.yoy_pct >= 0
                                ? "rgba(16, 185, 129, 0.14)"
                                : "rgba(239, 68, 68, 0.14)",
                            color:
                              repData.lifecycle.yoy_pct >= 0
                                ? "var(--accent-emerald)"
                                : "var(--accent-red)",
                          }}
                        >
                          完整月同比 {repData.lifecycle.yoy_pct > 0 ? "+" : ""}
                          {repData.lifecycle.yoy_pct}%
                        </span>
                      )}
                      {repData.lifecycle?.forecast_3m && (
                        <span
                          className="num px-2.5 py-0.5 rounded-full"
                          style={{
                            background: "var(--pill-bg)",
                            color: "var(--text-secondary)",
                          }}
                        >
                          未来 3 个月预估 {repData.lifecycle.forecast_3m.low_k}k–
                          {repData.lifecycle.forecast_3m.high_k}k / 月
                        </span>
                      )}
                    </div>
                  </div>

                  <InteractiveTrendChart points={trend24m} />

                  {Array.isArray(repData.lifecycle?.evidence) &&
                    repData.lifecycle.evidence.length > 0 && (
                      <ul className="mt-3 flex flex-col gap-1.5 text-[12.5px] leading-relaxed pl-4 list-disc">
                        {repData.lifecycle.evidence.map((ev: string, i: number) => (
                          <li key={i} style={{ color: "var(--text-secondary)" }}>
                            {ev}
                          </li>
                        ))}
                      </ul>
                    )}
                </section>

                {/* ④ Interactive Live Cost & Profit Calculator */}
                <EconomicsCalculator
                  initialPriceRub={Number(repData.economics?.price_rub) || 1290}
                  initialWeightG={Number(repData.economics?.weight_g) || 400}
                  initialReturnRatePct={
                    Number(repData.economics?.assumptions?.return_rate_pct) || 12
                  }
                  initialReferenceCostCny={repData.economics?.reference_cost_cny}
                  referenceCostSource={repData.economics?.reference_cost_source}
                  defaultFx={
                    Number(repData.economics?.assumptions?.fx_rub_per_cny) ||
                    economics.fx_rub_per_cny
                  }
                  defaultAdsPct={
                    Number(repData.economics?.assumptions?.ads_pct) ||
                    economics.ads_pct
                  }
                  defaultPayoutFxPct={
                    Number(repData.economics?.assumptions?.payout_fx_pct) ||
                    economics.payout_fx_pct
                  }
                  defaultTargetMarginPct={
                    Number(repData.economics?.assumptions?.target_margin_pct) ||
                    economics.target_margin_pct
                  }
                  lineScenario={repData.economics?.line_scenario}
                />

                {/* ⑤ Why It Sells: Segment + Benchmark Compare + Title Lift Words + Cross-Border Table */}
                <section className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
                  <div>
                    <h2 className="text-[15px] font-semibold mb-1">
                      为什么卖得好（标杆 Top 10 vs 普通款深度拆解）
                    </h2>
                    {repData.segment && (
                      <p
                        className="text-[12.5px]"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        统计口径：{repData.segment.definition}（共{" "}
                        {repData.segment.links} 条细分链接，占该词前 100 总销量的{" "}
                        {repData.segment.share_of_keyword_sales_pct}%）
                      </p>
                    )}
                  </div>

                  <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                    {/* Benchmark vs Ordinary Table */}
                    {compareRows.length > 0 && (
                      <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                        <h3 className="text-[13px] font-semibold mb-2">
                          标杆前 10 vs 普通款核心指标对比
                        </h3>
                        <table className="w-full text-[12px] border-collapse">
                          <thead>
                            <tr
                              style={{
                                color: "var(--text-muted)",
                                borderBottom: "1px solid var(--border-subtle)",
                              }}
                            >
                              <th className="text-left py-1.5 font-medium">指标</th>
                              <th className="text-right py-1.5 font-medium">标杆前 10</th>
                              <th className="text-right py-1.5 font-medium">普通款</th>
                            </tr>
                          </thead>
                          <tbody>
                            {compareRows.map((row, idx) => (
                              <tr
                                key={idx}
                                style={{
                                  borderBottom: "1px solid var(--border-subtle)",
                                }}
                              >
                                <td className="py-1.5" style={{ color: "var(--text-secondary)" }}>
                                  {row[0]}
                                </td>
                                <td className="num text-right py-1.5 font-bold">
                                  {row[1]}
                                </td>
                                <td
                                  className="num text-right py-1.5"
                                  style={{ color: "var(--text-muted)" }}
                                >
                                  {row[2]}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    )}

                    {/* Title High-Frequency Selling Words */}
                    {titleWords.length > 0 && (
                      <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                        <h3 className="text-[13px] font-semibold mb-2">
                          标题高频卖点词（标杆出现率 vs 普通款）
                        </h3>
                        <table className="w-full text-[12px] border-collapse">
                          <thead>
                            <tr
                              style={{
                                color: "var(--text-muted)",
                                borderBottom: "1px solid var(--border-subtle)",
                              }}
                            >
                              <th className="text-left py-1.5 font-medium">俄语卖点词</th>
                              <th className="text-right py-1.5 font-medium">标杆占比</th>
                              <th className="text-right py-1.5 font-medium">普通款占比</th>
                            </tr>
                          </thead>
                          <tbody>
                            {titleWords.map((w, idx) => (
                              <tr
                                key={idx}
                                style={{
                                  borderBottom: "1px solid var(--border-subtle)",
                                }}
                              >
                                <td className="py-1.5 font-medium">{w[0]}</td>
                                <td
                                  className="num text-right py-1.5 font-bold"
                                  style={{ color: "var(--accent-emerald)" }}
                                >
                                  {w[1]}%
                                </td>
                                <td
                                  className="num text-right py-1.5"
                                  style={{ color: "var(--text-muted)" }}
                                >
                                  {w[2]}%
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    )}
                  </div>

                  {/* Common Points & Differences */}
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                    <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                      <h3 className="text-[13px] font-semibold mb-2">标杆共同做法</h3>
                      <ul className="flex flex-col gap-1.5 text-[12.5px] leading-relaxed pl-4 list-disc">
                        {(repData.why_it_sells?.common_points || []).map(
                          (pt: string, i: number) => (
                            <li key={i}>{pt}</li>
                          )
                        )}
                      </ul>
                    </div>
                    <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                      <h3 className="text-[13px] font-semibold mb-2">
                        与普通款的核心差异
                      </h3>
                      <ul className="flex flex-col gap-1.5 text-[12.5px] leading-relaxed pl-4 list-disc">
                        {(repData.why_it_sells?.differences || []).map(
                          (pt: string, i: number) => (
                            <li key={i}>{pt}</li>
                          )
                        )}
                      </ul>
                    </div>
                  </div>

                  {/* Cross-Border Competitor Examples */}
                  <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                    <div className="flex items-center justify-between mb-2">
                      <h3 className="text-[13px] font-semibold">
                        细分中的跨境同行明细（共{" "}
                        {repData.why_it_sells?.cross_border?.sellers ?? 0} 家，占销量{" "}
                        {repData.why_it_sells?.cross_border?.sales_share_pct ?? 0}%）
                      </h3>
                    </div>
                    {cbExamples.length === 0 ? (
                      <div className="text-[12px]" style={{ color: "var(--accent-amber)" }}>
                        该细分前 100 中暂无跨境卖家成功先例，需警惕本土 FBO 垄断风险。
                      </div>
                    ) : (
                      <table className="w-full text-[12px] border-collapse">
                        <thead>
                          <tr
                            style={{
                              color: "var(--text-muted)",
                              borderBottom: "1px solid var(--border-subtle)",
                            }}
                          >
                            <th className="text-left py-1.5 font-medium">同行 SKU（点跳 Ozon）</th>
                            <th className="text-right py-1.5 font-medium">售价</th>
                            <th className="text-right py-1.5 font-medium">30天销量</th>
                            <th className="text-right py-1.5 font-medium">评价数</th>
                          </tr>
                        </thead>
                        <tbody>
                          {cbExamples.map((ex, i) => (
                            <tr
                              key={ex.sku || i}
                              style={{ borderBottom: "1px solid var(--border-subtle)" }}
                            >
                              <td className="py-1.5">
                                <button
                                  type="button"
                                  onClick={() =>
                                    void openExternalUrl(
                                      `https://www.ozon.ru/product/${ex.sku}/`
                                    )
                                  }
                                  className="inline-flex items-center gap-1 num font-medium bg-transparent border-0 p-0 cursor-pointer"
                                  style={{ color: "var(--accent-blue)" }}
                                >
                                  <span>{ex.sku}</span>
                                  <ExternalLink size={10} />
                                </button>
                              </td>
                              <td className="num text-right py-1.5">
                                {ex.price_rub != null
                                  ? `${Math.round(ex.price_rub)} ₽`
                                  : "—"}
                              </td>
                              <td className="num text-right py-1.5 font-semibold">
                                {ex.sales_30d != null
                                  ? Number(ex.sales_30d).toLocaleString()
                                  : "—"}
                              </td>
                              <td className="num text-right py-1.5">
                                {ex.reviews != null
                                  ? Number(ex.reviews).toLocaleString()
                                  : "—"}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                </section>

                {/* ⑥ Pricing & Price Band Bar Chart */}
                <section className="glass-l2 rounded-2xl p-5">
                  <h2 className="text-[15px] font-semibold mb-3">
                    定价策略与价格带销量分布
                  </h2>
                  {priceBands.length > 0 && (
                    <div className="flex flex-col gap-2 mb-3.5">
                      {priceBands.map(([start, pct], i) => {
                        const bw = Number(repData.pricing?.band_width) || 500;
                        return (
                          <div
                            key={i}
                            className="grid items-center gap-3 text-[12.5px]"
                            style={{ gridTemplateColumns: "130px 1fr 48px" }}
                          >
                            <span className="num" style={{ color: "var(--text-secondary)" }}>
                              {start.toLocaleString()}–{(start + bw).toLocaleString()} ₽
                            </span>
                            <div
                              className="h-3 rounded-full overflow-hidden"
                              style={{ background: "var(--bar-track)" }}
                            >
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${Math.min(100, Math.max(3, pct))}%`,
                                  background: "var(--accent-blue)",
                                }}
                              />
                            </div>
                            <span className="num text-right font-semibold">{pct}%</span>
                          </div>
                        );
                      })}
                    </div>
                  )}
                  <div className="rounded-xl p-3.5 text-[13px] leading-relaxed" style={{ background: "var(--pill-bg)" }}>
                    <div>
                      <strong>定价建议：</strong>
                      {repData.pricing?.advice || "—"}
                    </div>
                    {repData.pricing?.first_order_discount_rub != null && (
                      <div
                        className="text-[12px] mt-1"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        首单立减促销空间：约{" "}
                        <strong className="num">
                          {repData.pricing.first_order_discount_rub} ₽
                        </strong>
                      </div>
                    )}
                  </div>
                </section>

                {/* ⑦ Stocking & Listing Handoff Pack */}
                <section className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
                  <div className="flex items-center justify-between flex-wrap gap-2">
                    <h2 className="text-[15px] font-semibold">
                      备货计划与上架交接包（运营 / 美工直接可用）
                    </h2>
                    <button
                      type="button"
                      onClick={() => void copyText("handoff2", buildHandoffBrief())}
                      className="inline-flex items-center gap-1 px-3 py-1 rounded-lg text-[12px] font-medium border-0 cursor-pointer"
                      style={{
                        background: "rgba(16, 185, 129, 0.14)",
                        color: "var(--accent-emerald)",
                      }}
                    >
                      {copiedKey === "handoff2" ? <Check size={12} /> : <ClipboardList size={12} />}
                      <span>
                        {copiedKey === "handoff2" ? "已复制交接单" : "一键复制完整交接单"}
                      </span>
                    </button>
                  </div>

                  {/* Stocking Cards */}
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                    <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        首批备货量（国内仓）
                      </div>
                      <div className="text-[13.5px] font-semibold mt-0.5">
                        {repData.stocking?.first_batch || "—"}
                      </div>
                    </div>
                    <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        补货节奏
                      </div>
                      <div className="text-[13.5px] font-semibold mt-0.5">
                        {repData.stocking?.reorder_cycle || "每 2 周"}
                      </div>
                    </div>
                  </div>

                  {(repData.stocking?.stop_date || repData.stocking?.battery_note) && (
                    <div className="flex flex-col gap-2">
                      {repData.stocking?.stop_date && (
                        <div
                          className="rounded-xl p-3 flex items-center gap-2 text-[12.5px]"
                          style={{
                            background: "rgba(245, 158, 11, 0.14)",
                            border: "1px solid rgba(245, 158, 11, 0.3)",
                          }}
                        >
                          <CalendarClock size={15} style={{ color: "var(--accent-amber)" }} />
                          <span>
                            <strong>季节停补预警：</strong>请在{" "}
                            <strong>{repData.stocking.stop_date}</strong> 前停止补货，防止过季压库。
                          </span>
                        </div>
                      )}
                      {repData.stocking?.battery_note && (
                        <div
                          className="rounded-xl p-3 flex items-center gap-2 text-[12.5px]"
                          style={{
                            background: "rgba(59, 130, 246, 0.10)",
                            border: "1px solid rgba(59, 130, 246, 0.24)",
                          }}
                        >
                          <BatteryCharging size={15} style={{ color: "var(--accent-blue)" }} />
                          <span>
                            <strong>带电物流提醒：</strong>
                            {repData.stocking.battery_note}
                          </span>
                        </div>
                      )}
                    </div>
                  )}

                  {/* Russian Title + Copy + Must-Have Points + Main Image Checklist */}
                  {repData.listing && (
                    <div className="rounded-xl p-4 flex flex-col gap-3" style={{ background: "var(--pill-bg)" }}>
                      <div>
                        <div className="flex items-center justify-between gap-2 mb-1">
                          <span className="text-[12px] font-semibold">
                            建议俄语商品标题
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              void copyText("titleRu", repData.listing.title_ru || "")
                            }
                            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] font-medium border-0 cursor-pointer"
                            style={{
                              background: "var(--card-bg)",
                              color: "var(--accent-blue)",
                            }}
                          >
                            {copiedKey === "titleRu" ? <Check size={11} /> : <Copy size={11} />}
                            <span>
                              {copiedKey === "titleRu" ? "已复制" : "复制俄语标题"}
                            </span>
                          </button>
                        </div>
                        <div
                          className="rounded-lg p-2.5 text-[13.5px] font-medium select-all"
                          style={{
                            background: "var(--card-bg)",
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          {repData.listing.title_ru}
                        </div>
                        {repData.listing.title_zh && (
                          <div
                            className="text-[12px] mt-1"
                            style={{ color: "var(--text-muted)" }}
                          >
                            中文对照：{repData.listing.title_zh}
                          </div>
                        )}
                      </div>

                      <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
                        <div>
                          <div className="text-[12px] font-semibold mb-1.5">
                            详情页必写卖点清单
                          </div>
                          <ul className="flex flex-col gap-1 text-[12.5px] leading-relaxed pl-4 list-disc">
                            {(repData.listing.must_have_points || []).map(
                              (pt: string, i: number) => (
                                <li key={i}>{pt}</li>
                              )
                            )}
                          </ul>
                        </div>
                        <div>
                          <div className="text-[12px] font-semibold mb-1.5">
                            美工主图拍摄要点
                          </div>
                          <ul className="flex flex-col gap-1 text-[12.5px] leading-relaxed pl-4 list-disc">
                            {(repData.listing.main_image_points || []).map(
                              (pt: string, i: number) => (
                                <li key={i}>{pt}</li>
                              )
                            )}
                          </ul>
                        </div>
                      </div>
                    </div>
                  )}
                </section>

                {/* ⑧ Risks & Clickable Data Sources */}
                <section className="glass-l2 rounded-2xl p-5 flex flex-col gap-3">
                  <div>
                    <h2 className="text-[15px] font-semibold mb-2">风险提示</h2>
                    <div
                      className="rounded-xl p-3.5 flex flex-col gap-2 text-[12.5px]"
                      style={{
                        background: "rgba(245, 158, 11, 0.10)",
                        border: "1px solid rgba(245, 158, 11, 0.25)",
                      }}
                    >
                      {(repData.risks || []).map((rk: string, i: number) => (
                        <div key={i} className="flex items-start gap-2">
                          <AlertTriangle
                            size={14}
                            className="shrink-0 mt-0.5"
                            style={{ color: "var(--accent-amber)" }}
                          />
                          <span>{rk}</span>
                        </div>
                      ))}
                    </div>
                  </div>

                  {sources.length > 0 && (
                    <div>
                      <div
                        className="text-[11.5px] font-semibold mb-1.5"
                        style={{ color: "var(--text-muted)" }}
                      >
                        数据来源与核查日期（截至 {repData.data_as_of || activeReport.created_at.slice(0, 10)}）
                      </div>
                      <div className="flex flex-wrap gap-2">
                        {sources.map((s, i) => {
                          const isHttp = String(s.url || "").startsWith("http");
                          return isHttp ? (
                            <button
                              key={i}
                              type="button"
                              onClick={() => void openExternalUrl(s.url)}
                              className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] cursor-pointer"
                              style={{
                                background: "var(--pill-bg)",
                                border: "1px solid var(--border-subtle)",
                                color: "var(--accent-blue)",
                              }}
                            >
                              <span>
                                {s.label} ({s.date})
                              </span>
                              <ExternalLink size={10} />
                            </button>
                          ) : (
                            <span
                              key={i}
                              className="px-2.5 py-1 rounded-lg text-[11.5px]"
                              style={{
                                background: "var(--pill-bg)",
                                color: "var(--text-secondary)",
                              }}
                            >
                              {s.label} ({s.date})
                            </span>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </section>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
