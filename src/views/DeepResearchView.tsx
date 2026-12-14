import React, { useEffect, useState } from "react";
import {
  ArrowUpToLine,
  XCircle,
  RotateCcw,
  RefreshCw,
  Package,
  Microscope,
  AlertTriangle,
} from "lucide-react";
import type { ResearchReportView, ResearchTaskView } from "../types/api";
import { api } from "../lib/tauri";

interface DeepResearchViewProps {
  tasks: ResearchTaskView[];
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

function buildSvgTrendPath(points: [string, number][]): { line: string; area: string; lastX: number; lastY: number } {
  if (!points.length) return { line: "", area: "", lastX: 0, lastY: 0 };
  const values = points.map((p) => Number(p[1]) || 0);
  const minV = Math.min(...values);
  const maxV = Math.max(...values, minV + 1);
  const w = 580;
  const h = 84;
  const padX = 12;
  const padY = 10;

  const coords = values.map((v, i) => {
    const x = padX + (values.length === 1 ? w / 2 : (i / (values.length - 1)) * w);
    const y = padY + (1 - (v - minV) / (maxV - minV)) * h;
    return [Math.round(x), Math.round(y)] as const;
  });

  const line = coords.map(([x, y], i) => `${i === 0 ? "M" : "L"}${x} ${y}`).join(" ");
  const last = coords[coords.length - 1];
  const first = coords[0];
  const area = `${line} L${last[0]} 100 L${first[0]} 100 Z`;
  return { line, area, lastX: last[0], lastY: last[1] };
}

export const DeepResearchView: React.FC<DeepResearchViewProps> = ({
  tasks,
  onBoost,
  onCancel,
  onRetry,
  onRerun,
}) => {
  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(
    tasks[0]?.task_id ?? null
  );
  const [reports, setReports] = useState<ResearchReportView[]>([]);
  const [selectedReportId, setSelectedReportId] = useState<string | null>(null);
  const [loadingReports, setLoadingReports] = useState(false);

  const selectedTask =
    tasks.find((t) => t.task_id === selectedTaskId) ?? tasks[0] ?? null;

  useEffect(() => {
    if (!selectedTask) {
      setReports([]);
      return;
    }
    setLoadingReports(true);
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

  const repData = activeReport?.report ?? {};
  const trend24m: [string, number][] = Array.isArray(repData.lifecycle?.trend_24m)
    ? repData.lifecycle.trend_24m
    : [];
  const trendSvg = buildSvgTrendPath(trend24m);
  const invMatches: any[] = Array.isArray(repData.inventory_match)
    ? repData.inventory_match
    : [];
  const topSpotlight =
    invMatches.find(
      (m) =>
        (m.sku_status === "slow_moving" || m.sku_status === "clearance") &&
        (m.available_stock ?? 0) > 0
    ) ?? invMatches[0];

  return (
    <div className="flex-1 flex overflow-hidden">
      {/* Left 268px Task Queue */}
      <aside
        className="glass-l1 w-[268px] shrink-0 p-3.5 flex flex-col gap-2 overflow-y-auto"
        style={{ borderRight: "1px solid var(--border-subtle)" }}
      >
        <div
          className="text-[11px] font-semibold tracking-[0.05em] px-1.5 py-1"
          style={{ color: "var(--text-muted)" }}
        >
          调研任务队列（单线程防顶号）
        </div>

        {tasks.length === 0 ? (
          <div
            className="rounded-xl p-4 text-[12.5px] text-center mt-4"
            style={{ background: "var(--pill-bg)", color: "var(--text-muted)" }}
          >
            暂无调研任务。在「今日推荐」按 <span className="kbd">3</span> 可加入异步调研。
          </div>
        ) : (
          tasks.map((t) => {
            const isSelected = selectedTask?.task_id === t.task_id;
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
                onClick={() => setSelectedTaskId(t.task_id)}
                className="group rounded-xl p-3 cursor-pointer transition-all"
                style={{
                  background: isSelected ? "var(--card-bg)" : "transparent",
                  border: isSelected
                    ? "1px solid var(--border-glass)"
                    : "1px solid transparent",
                  boxShadow: isSelected ? "0 4px 16px rgba(15, 23, 42, 0.05)" : "none",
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
                    `执行中 · ${t.step || "分析中"} (${t.progress_pct}%)`}
                  {t.status === "queued" && `排队中 · 优先级 ${t.priority}`}
                  {t.status === "completed" &&
                    `已完成 · v${t.latest_version ?? 1} · ${t.latest_verdict_label ?? ""}`}
                  {t.status === "failed" && `失败 · 尝试 ${t.attempts}/3`}
                  {t.status === "canceled" && "已取消"}
                </div>

                {/* 3px thin progress bar ONLY on running task */}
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

                {/* Hover quick actions */}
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
                      <span>立即调研</span>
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
                      <span>重试</span>
                    </button>
                  )}
                </div>
              </div>
            );
          })
        )}
      </aside>

      {/* Right Magazine-Style Report Canvas (680-720px max width, generous whitespace) */}
      <div className="flex-1 overflow-y-auto px-8 py-6">
        {!selectedTask ? (
          <div className="h-full flex flex-col items-center justify-center text-center max-w-[420px] mx-auto">
            <Microscope
              size={34}
              strokeWidth={1.3}
              className="mb-3"
              style={{ color: "var(--text-muted)" }}
            />
            <h2 className="text-[16px] font-semibold mb-1.5">深度调研报告画布</h2>
            <p className="text-[13px]" style={{ color: "var(--text-secondary)" }}>
              选择左侧队列中的任意商品，查看标杆共性、24 个月生命周期曲线、店小秘货盘匹配与 500 g / 1,500 ₽ 经营测算。
            </p>
          </div>
        ) : loadingReports ? (
          <div className="max-w-[700px] mx-auto text-[13px]" style={{ color: "var(--text-muted)" }}>
            正在载入报告...
          </div>
        ) : !activeReport ? (
          <div className="max-w-[700px] mx-auto glass-l2 rounded-2xl p-8 text-center">
            <h2 className="text-[17px] font-semibold mb-2">
              {selectedTask.title_zh || selectedTask.title_ru}
            </h2>
            <p className="text-[13px] mb-4" style={{ color: "var(--text-secondary)" }}>
              {selectedTask.status === "running"
                ? `Antigravity 正在执行深度调研：${selectedTask.step || "准备中"}（${selectedTask.progress_pct}%）`
                : selectedTask.status === "queued"
                  ? "任务正在排队中，每 10 分钟轮询任务会自动领取执行。如需提前，可在左侧点击「立即调研」置顶。"
                  : selectedTask.last_error || "尚未生成调研报告。"}
            </p>
            {selectedTask.status === "failed" && (
              <button
                type="button"
                onClick={() => void onRetry(selectedTask.task_id)}
                className="px-4 py-2 rounded-xl text-[13px] font-medium text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                重新排队调研
              </button>
            )}
          </div>
        ) : (
          <div className="max-w-[700px] mx-auto flex flex-col gap-4 pb-8">
            {/* Report Header + Version Switcher + Rerun */}
            <div className="flex items-center justify-between gap-3 flex-wrap">
              <h1 className="text-[19px] font-semibold">
                {selectedTask.title_zh || selectedTask.title_ru}
              </h1>
              <div className="flex items-center gap-2">
                {formalReports.length > 0 && (
                  <select
                    aria-label="报告版本"
                    value={activeReport.report_id}
                    onChange={(e) => setSelectedReportId(e.target.value)}
                    className="opaque-input rounded-full px-3 py-1 text-[12px] num"
                  >
                    {formalReports.map((r) => (
                      <option key={r.report_id} value={r.report_id}>
                        报告 v{r.version} · {r.created_at.slice(0, 10)}
                      </option>
                    ))}
                    {orphanDrafts.map((d) => (
                      <option key={d.report_id} value={d.report_id}>
                        [孤立草稿] {d.created_at.slice(0, 16).replace("T", " ")}
                      </option>
                    ))}
                  </select>
                )}

                <button
                  type="button"
                  onClick={() => void onRerun(selectedTask.product_key)}
                  className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[12px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <RefreshCw size={12} />
                  <span>重跑新版</span>
                </button>
              </div>
            </div>

            {activeReport.is_orphan_draft && (
              <div
                className="rounded-xl p-3 text-[12px] flex items-center gap-2"
                style={{
                  background: "rgba(245, 158, 11, 0.12)",
                  border: "1px solid rgba(245, 158, 11, 0.25)",
                }}
              >
                <AlertTriangle size={14} style={{ color: "var(--accent-amber)" }} />
                <span>此份为租约失效后延迟提交的「孤立草稿」，仅供对比参考，不覆盖正式版本。</span>
              </div>
            )}

            {/* Verdict Hero Card */}
            <section className="glass-l2 rounded-2xl p-5">
              <div className="flex items-center gap-2.5 mb-2">
                <span
                  className="px-2.5 py-0.5 rounded-full text-[12px] font-semibold"
                  style={VERDICT_STYLE[activeReport.verdict] ?? VERDICT_STYLE.watch}
                >
                  {activeReport.verdict_label}
                </span>
                {repData.lifecycle?.stage_label && (
                  <span className="text-[12px]" style={{ color: "var(--text-muted)" }}>
                    {repData.lifecycle.stage_label} · 置信度 {repData.lifecycle.confidence || "—"}
                  </span>
                )}
              </div>

              <p
                className="text-[13.5px] leading-relaxed mb-4"
                style={{ color: "var(--text-secondary)" }}
              >
                {activeReport.one_liner}
              </p>

              <div
                className="grid grid-cols-3 gap-3 pt-3.5"
                style={{ borderTop: "1px solid var(--border-subtle)" }}
              >
                <div>
                  <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    建议售价
                  </div>
                  <div className="num text-[16px] font-semibold mt-0.5">
                    {repData.economics?.price_rub
                      ? `${repData.economics.price_rub} ₽`
                      : repData.pricing?.advice?.slice(0, 14) || "—"}
                  </div>
                </div>
                <div>
                  <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    采购价上限
                  </div>
                  <div className="num text-[16px] font-semibold mt-0.5">
                    {repData.economics?.purchase_ceiling_cny != null
                      ? `¥${repData.economics.purchase_ceiling_cny}`
                      : "—"}
                  </div>
                </div>
                <div>
                  <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    参考毛利率
                  </div>
                  <div
                    className="num text-[16px] font-semibold mt-0.5"
                    style={{ color: "var(--accent-emerald)" }}
                  >
                    {repData.economics?.est_margin_pct_at_reference != null
                      ? `${repData.economics.est_margin_pct_at_reference}%`
                      : "—"}
                  </div>
                </div>
              </div>
            </section>

            {/* Dianxiaomi Inventory Match Spotlight Card */}
            {topSpotlight && (
              <section
                className="rounded-[14px] px-4 py-3.5 flex items-center justify-between gap-4"
                style={{
                  background: "rgba(245, 158, 11, 0.10)",
                  border: "1px solid rgba(245, 158, 11, 0.25)",
                }}
              >
                <div className="min-w-0">
                  <div
                    className="text-[11px] font-semibold mb-0.5 flex items-center gap-1.5"
                    style={{ color: "#b45309" }}
                  >
                    <Package size={12} />
                    <span>
                      店小秘货盘匹配 · 相似度 {Math.round((topSpotlight.similarity ?? 0) * 100)}%
                    </span>
                  </div>
                  <div className="text-[13.5px] font-medium truncate">
                    {topSpotlight.sku_code} ·{" "}
                    {topSpotlight.sku_status === "slow_moving"
                      ? "滞销现货"
                      : topSpotlight.sku_status === "clearance"
                        ? "清仓现货"
                        : "在售现货"}{" "}
                    <span className="num">{topSpotlight.available_stock ?? 0}</span> 件 · 参考价{" "}
                    <span className="num">¥{topSpotlight.reference_price_cny ?? "—"}</span>
                    {topSpotlight.weight_g ? `（${topSpotlight.weight_g} g）` : ""}
                  </div>
                  {topSpotlight.reason && (
                    <div className="text-[12px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
                      {topSpotlight.reason}
                    </div>
                  )}
                </div>
                <span
                  className="shrink-0 px-2.5 py-1 rounded-lg text-[12px] font-semibold"
                  style={{ background: "var(--pill-active)", color: "#b45309" }}
                >
                  {topSpotlight.suggestion || "建议借鉴"}
                </span>
              </section>
            )}

            {/* 24-Month Search Trend Solid-Background Chart Card (Opaque boundary #2) */}
            {trend24m.length > 0 && (
              <section className="opaque-chart rounded-2xl p-4">
                <div className="flex items-baseline justify-between mb-2">
                  <span className="text-[13px] font-semibold">
                    近 24 个月关键词搜索趋势（千次/月）
                  </span>
                  {repData.lifecycle?.yoy_pct != null && (
                    <span
                      className="num text-[12px] font-semibold"
                      style={{
                        color:
                          repData.lifecycle.yoy_pct >= 0
                            ? "var(--accent-emerald)"
                            : "var(--accent-red)",
                      }}
                    >
                      同比 {repData.lifecycle.yoy_pct >= 0 ? "+" : ""}
                      {repData.lifecycle.yoy_pct}%
                    </span>
                  )}
                </div>
                <svg viewBox="0 0 604 104" width="100%" height="96">
                  <defs>
                    <linearGradient id="trendArea" x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="#3b82f6" stopOpacity="0.22" />
                      <stop offset="100%" stopColor="#3b82f6" stopOpacity="0" />
                    </linearGradient>
                  </defs>
                  <path d={trendSvg.area} fill="url(#trendArea)" />
                  <path
                    d={trendSvg.line}
                    fill="none"
                    stroke="#3b82f6"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                  <circle cx={trendSvg.lastX} cy={trendSvg.lastY} r="4" fill="#3b82f6" />
                </svg>
              </section>
            )}

            {/* Collapsible Sections for Low-Density Progressive Disclosure */}
            <details
              open
              className="rounded-[14px] px-4 py-3.5"
              style={{
                background: "var(--card-bg)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <summary className="text-[13px] font-semibold cursor-pointer">
                经营测算与临界物流台阶（500 g / 1,500 ₽）
              </summary>
              <div
                className="mt-2.5 pt-2.5 text-[12.5px] leading-relaxed flex flex-col gap-1.5"
                style={{
                  borderTop: "1px solid var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <div>
                  当前方案：{repData.economics?.logistics_group || "—"} 档（
                  <span className="num">{repData.economics?.weight_g ?? "—"} g</span>，运费{" "}
                  <span className="num">¥{repData.economics?.logistics_cny ?? "—"}</span>，佣金{" "}
                  <span className="num">{repData.economics?.commission_pct ?? "—"}%</span>），采购上限{" "}
                  <span className="num font-semibold">
                    ¥{repData.economics?.purchase_ceiling_cny ?? "—"}
                  </span>
                  。
                </div>
                {repData.economics?.line_scenario && (
                  <div>
                    卡线方案（≤500 g / ≤1,500 ₽）：售价{" "}
                    <span className="num">{repData.economics.line_scenario.price_rub} ₽</span>、包装{" "}
                    <span className="num">{repData.economics.line_scenario.weight_g} g</span>，采购上限可提升至{" "}
                    <span className="num font-semibold">
                      ¥{repData.economics.line_scenario.purchase_ceiling_cny}
                    </span>
                    。
                  </div>
                )}
              </div>
            </details>

            <details
              className="rounded-[14px] px-4 py-3.5"
              style={{
                background: "var(--card-bg)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <summary className="text-[13px] font-semibold cursor-pointer">
                定价、首批备货与 Listing 要点
              </summary>
              <div
                className="mt-2.5 pt-2.5 text-[12.5px] leading-relaxed flex flex-col gap-1.5"
                style={{
                  borderTop: "1px solid var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {repData.pricing?.advice && <div>定价建议：{repData.pricing.advice}</div>}
                {repData.stocking?.first_batch && (
                  <div>
                    备货建议：首批 {repData.stocking.first_batch} · 补货周期{" "}
                    {repData.stocking.reorder_cycle || "每 2 周"}
                  </div>
                )}
                {repData.listing?.title_ru && (
                  <div>
                    建议标题：{repData.listing.title_ru}（{repData.listing.title_zh}）
                  </div>
                )}
              </div>
            </details>

            <details
              className="rounded-[14px] px-4 py-3.5"
              style={{
                background: "var(--card-bg)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <summary className="text-[13px] font-semibold cursor-pointer">
                为什么卖得好（标杆共性与差异）
              </summary>
              <div
                className="mt-2.5 pt-2.5 text-[12.5px] leading-relaxed flex flex-col gap-2"
                style={{
                  borderTop: "1px solid var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {Array.isArray(repData.why_it_sells?.common_points) && (
                  <ul className="list-disc pl-5 flex flex-col gap-1">
                    {repData.why_it_sells.common_points.map((pt: string, i: number) => (
                      <li key={i}>{pt}</li>
                    ))}
                  </ul>
                )}
                {Array.isArray(repData.why_it_sells?.differences) && (
                  <ul className="list-disc pl-5 flex flex-col gap-1">
                    {repData.why_it_sells.differences.map((d: string, i: number) => (
                      <li key={i}>{d}</li>
                    ))}
                  </ul>
                )}
              </div>
            </details>

            {Array.isArray(repData.risks) && repData.risks.length > 0 && (
              <details
                className="rounded-[14px] px-4 py-3.5"
                style={{
                  background: "var(--card-bg)",
                  border: "1px solid var(--border-subtle)",
                }}
              >
                <summary className="text-[13px] font-semibold cursor-pointer">
                  风险提示与数据来源（{repData.data_as_of || activeReport.created_at.slice(0, 10)}）
                </summary>
                <div
                  className="mt-2.5 pt-2.5 text-[12.5px] leading-relaxed"
                  style={{
                    borderTop: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <ul className="list-disc pl-5 flex flex-col gap-1">
                    {repData.risks.map((r: string, i: number) => (
                      <li key={i}>{r}</li>
                    ))}
                  </ul>
                </div>
              </details>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
