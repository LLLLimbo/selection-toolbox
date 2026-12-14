import React, { useEffect, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { X, Link2, BarChart3, RotateCcw } from "lucide-react";
import {
  TIER_LABELS,
  passReasonLabel,
  type CandidatePoolItem,
  type DevelopedPoolItem,
  type DevelopedPoolSummary,
  type FeedbackSummary,
  type PassedPoolItem,
  type WatchPoolItem,
} from "../types/api";

interface SelectionPoolsViewProps {
  watchPool: WatchPoolItem[];
  candidatePool: CandidatePoolItem[];
  passedPool: PassedPoolItem[];
  developedSummary: DevelopedPoolSummary | null;
  feedback: FeedbackSummary | null;
  onWatchAction: (productKey: string, action: "candidate" | "research" | "pass") => Promise<void>;
  onRestorePassed: (productKey: string) => Promise<void>;
  onUpdateCandidateStage: (productKey: string, stage: string) => Promise<void>;
  onLinkDeveloped: (
    productKey: string,
    dxmSkuCode: string,
    ozonProductId: string
  ) => Promise<void>;
}

type PoolTab = "candidate" | "watch" | "developed" | "passed";

export const SelectionPoolsView: React.FC<SelectionPoolsViewProps> = ({
  watchPool,
  candidatePool,
  passedPool,
  developedSummary,
  feedback,
  onWatchAction,
  onRestorePassed,
  onUpdateCandidateStage,
  onLinkDeveloped,
}) => {
  const [poolTab, setPoolTab] = useState<PoolTab>("candidate");
  const [tabInitialized, setTabInitialized] = useState(false);

  useEffect(() => {
    if (tabInitialized) return;
    if (candidatePool.length > 0) {
      setPoolTab("candidate");
      setTabInitialized(true);
    } else if (watchPool.length > 0) {
      setPoolTab("watch");
      setTabInitialized(true);
    } else if ((developedSummary?.items.length ?? 0) > 0) {
      setPoolTab("developed");
      setTabInitialized(true);
    } else if (passedPool.length > 0) {
      setPoolTab("passed");
      setTabInitialized(true);
    }
  }, [tabInitialized, candidatePool.length, watchPool.length, developedSummary, passedPool.length]);
  const [selectedWatch, setSelectedWatch] = useState<WatchPoolItem | null>(null);
  const [selectedCand, setSelectedCand] = useState<CandidatePoolItem | null>(null);
  const [selectedDev, setSelectedDev] = useState<DevelopedPoolItem | null>(null);

  const [linkDxmSku, setLinkDxmSku] = useState("");
  const [linkOzonId, setLinkOzonId] = useState("");
  const [linking, setLinking] = useState(false);

  const closeInspector = () => {
    setSelectedWatch(null);
    setSelectedCand(null);
    setSelectedDev(null);
  };

  const handleLinkSubmit = async () => {
    if (!selectedCand || (!linkDxmSku.trim() && !linkOzonId.trim())) return;
    setLinking(true);
    try {
      await onLinkDeveloped(
        selectedCand.product_key,
        linkDxmSku.trim(),
        linkOzonId.trim()
      );
      setLinkDxmSku("");
      setLinkOzonId("");
      setSelectedCand(null);
      setPoolTab("developed");
    } finally {
      setLinking(false);
    }
  };

  const developedItems = developedSummary?.items ?? [];

  return (
    <div className="relative flex-1 flex flex-col px-7 py-5 overflow-hidden">
      {/* Header: Centered Frosted Segmented Control + Feedback Summary Button */}
      <div className="flex items-center justify-between mb-4 shrink-0">
        <div
          className="inline-flex p-1 rounded-[11px] gap-1"
          style={{ background: "var(--pill-bg)" }}
          role="tablist"
        >
          {(
            [
              ["candidate", "候选池", candidatePool.length],
              ["watch", "观察池", watchPool.length],
              ["developed", "已开发", developedItems.length],
              ["passed", "已淘汰", passedPool.length],
            ] as const
          ).map(([id, label, count]) => {
            const active = poolTab === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => {
                  setPoolTab(id);
                  closeInspector();
                }}
                className="px-3.5 py-1.5 rounded-[8px] text-[12.5px] font-medium border-0 cursor-pointer transition-all"
                style={{
                  background: active ? "var(--pill-active)" : "transparent",
                  color: active ? "var(--text-primary)" : "var(--text-secondary)",
                  boxShadow: active ? "0 1px 4px rgba(15, 23, 42, 0.08)" : "none",
                }}
              >
                {label} <span className="num opacity-75 ml-0.5">{count}</span>
              </button>
            );
          })}
        </div>

        {/* Feedback Calibration Summary Modal */}
        <Dialog.Root>
          <Dialog.Trigger asChild>
            <button
              type="button"
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer"
              style={{
                background: "var(--pill-bg)",
                border: "1px solid var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              <BarChart3 size={13} strokeWidth={1.5} />
              <span>反馈校准摘要</span>
            </button>
          </Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Overlay className="fixed inset-0 bg-black/20 backdrop-blur-[2px] z-40" />
            <Dialog.Content className="glass-sheet fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[560px] max-w-[92vw] max-h-[82vh] overflow-y-auto rounded-2xl p-6 z-50">
              <div className="flex items-center justify-between mb-4">
                <Dialog.Title className="text-[15px] font-semibold">
                  经营反馈与选品校准摘要
                </Dialog.Title>
                <Dialog.Close className="p-1 rounded-full cursor-pointer border-0 bg-transparent">
                  <X size={16} />
                </Dialog.Close>
              </div>

              {feedback?.notes && feedback.notes.length > 0 && (
                <div
                  className="rounded-xl p-3 mb-4 text-[12.5px] flex flex-col gap-1"
                  style={{
                    background: "rgba(59, 130, 246, 0.08)",
                    border: "1px solid rgba(59, 130, 246, 0.2)",
                  }}
                >
                  {feedback.notes.map((n, i) => (
                    <div key={i}>• {n}</div>
                  ))}
                </div>
              )}

              <div className="text-[11.5px] font-semibold mb-2" style={{ color: "var(--text-muted)" }}>
                按推荐档位命中率
              </div>
              <div className="grid grid-cols-3 gap-2 mb-4">
                {(feedback?.by_tier ?? []).length === 0 ? (
                  <div className="col-span-3 text-[12.5px]" style={{ color: "var(--text-muted)" }}>
                    暂无足够已开发商品样本
                  </div>
                ) : (
                  feedback!.by_tier.map((t) => (
                    <div
                      key={t.tier}
                      className="rounded-xl p-3"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        {TIER_LABELS[t.tier] || t.tier}
                      </div>
                      <div className="num text-[17px] font-semibold mt-0.5">
                        {t.hit_rate_pct}%
                      </div>
                      <div className="num text-[11px]" style={{ color: "var(--text-muted)" }}>
                        命中 {t.hit} / {t.developed}
                      </div>
                    </div>
                  ))
                )}
              </div>

              <div className="text-[11.5px] font-semibold mb-2" style={{ color: "var(--text-muted)" }}>
                近 30 天「不感兴趣」理由分布
              </div>
              <div className="flex flex-wrap gap-2">
                {(feedback?.pass_reasons_30d ?? []).length === 0 ? (
                  <span className="text-[12.5px]" style={{ color: "var(--text-muted)" }}>
                    暂无淘汰记录
                  </span>
                ) : (
                  feedback!.pass_reasons_30d.map((r) => (
                    <span
                      key={r.code}
                      className="px-2.5 py-1 rounded-full text-[12px] num"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      {passReasonLabel(r.code)} · {r.n} 次
                    </span>
                  ))
                )}
              </div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      </div>

      {/* Developed Pool: Max 3 Airy Top KPIs */}
      {poolTab === "developed" && (
        <div className="grid grid-cols-3 gap-3 mb-4 shrink-0">
          <div className="glass-l2 rounded-[14px] px-4 py-3">
            <div className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              在追踪商品
            </div>
            <div className="num text-[18px] font-semibold mt-0.5">
              {developedSummary?.tracking_count ?? 0} 个
            </div>
          </div>
          <div className="glass-l2 rounded-[14px] px-4 py-3">
            <div className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              平均实测毛利 vs 预测
            </div>
            <div
              className="num text-[18px] font-semibold mt-0.5"
              style={{ color: "var(--accent-emerald)" }}
            >
              {developedSummary?.avg_actual_margin_pct != null
                ? `${developedSummary.avg_actual_margin_pct}%`
                : "—"}{" "}
              /{" "}
              {developedSummary?.avg_predicted_margin_pct != null
                ? `${developedSummary.avg_predicted_margin_pct}%`
                : "—"}
            </div>
          </div>
          <div className="glass-l2 rounded-[14px] px-4 py-3">
            <div className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              待配对店小秘 SKU
            </div>
            <div
              className="num text-[18px] font-semibold mt-0.5"
              style={{
                color:
                  (developedSummary?.unpaired_count ?? 0) > 0
                    ? "var(--accent-amber)"
                    : "var(--text-primary)",
              }}
            >
              {developedSummary?.unpaired_count ?? 0} 个
            </div>
          </div>
        </div>
      )}

      {/* 4-Column, 64px-Row, Zero-Vertical-Gridline Glass Table */}
      <div className="glass-l2 flex-1 rounded-2xl overflow-y-auto px-3 py-1.5">
        {poolTab === "watch" && (
          <>
            <div
              className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-10 px-3 text-[11.5px] font-medium"
              style={{ color: "var(--text-muted)", borderBottom: "1px solid var(--border-subtle)" }}
            >
              <div>商品名称</div>
              <div>当前售价</div>
              <div>较昨日销量</div>
              <div>观察天数</div>
            </div>
            {watchPool.length === 0 ? (
              <div className="py-12 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                观察池为空。在「今日选品」按 <span className="kbd">2</span> 加入观察。
              </div>
            ) : (
              watchPool.map((w) => (
                <div
                  key={w.product_key}
                  onClick={() => setSelectedWatch(w)}
                  className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-[64px] px-3 rounded-[10px] cursor-pointer transition-colors hover:bg-slate-500/5"
                  style={{ borderBottom: "1px solid var(--border-subtle)" }}
                >
                  <div className="min-w-0 pr-3">
                    <div className="text-[13.5px] font-medium truncate">
                      {w.title_zh || w.title_ru}
                    </div>
                    <div className="text-[11.5px] num" style={{ color: "var(--text-muted)" }}>
                      Ozon SKU {w.sku}
                    </div>
                  </div>
                  <div className="num text-[13px]">
                    {w.price_rub != null ? `${Math.round(w.price_rub).toLocaleString()} ₽` : "—"}
                  </div>
                  <div
                    className="num text-[13px]"
                    style={{
                      color:
                        (w.delta_sales_pct ?? 0) >= 0
                          ? "var(--accent-emerald)"
                          : "var(--accent-red)",
                    }}
                  >
                    {w.delta_sales_pct != null
                      ? `${w.delta_sales_pct >= 0 ? "+" : ""}${w.delta_sales_pct}%`
                      : "—"}
                  </div>
                  <div>
                    <span
                      className="inline-block px-2.5 py-0.5 rounded-full text-[11.5px] font-medium num"
                      style={
                        w.overdue
                          ? { background: "rgba(245, 158, 11, 0.14)", color: "#b45309" }
                          : { background: "rgba(59, 130, 246, 0.12)", color: "var(--accent-blue)" }
                      }
                    >
                      {w.watch_days} 天{w.overdue ? "（提醒）" : ""}
                    </span>
                  </div>
                </div>
              ))
            )}
          </>
        )}

        {poolTab === "candidate" && (
          <>
            <div
              className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-10 px-3 text-[11.5px] font-medium"
              style={{ color: "var(--text-muted)", borderBottom: "1px solid var(--border-subtle)" }}
            >
              <div>商品名称</div>
              <div>开发阶段</div>
              <div>采购上限 / 预测毛利</div>
              <div>关联状态</div>
            </div>
            {candidatePool.length === 0 ? (
              <div className="py-12 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                候选池为空。在「今日选品」按 <span className="kbd">4</span> 加入候选。
              </div>
            ) : (
              candidatePool.map((c) => (
                <div
                  key={c.product_key}
                  onClick={() => {
                    setSelectedCand(c);
                    setLinkDxmSku(c.dxm_sku_code || "");
                    setLinkOzonId(c.ozon_product_id || "");
                  }}
                  className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-[64px] px-3 rounded-[10px] cursor-pointer transition-colors hover:bg-slate-500/5"
                  style={{ borderBottom: "1px solid var(--border-subtle)" }}
                >
                  <div className="min-w-0 pr-3">
                    <div className="text-[13.5px] font-medium truncate">
                      {c.title_zh || c.title_ru}
                    </div>
                    <div className="text-[11.5px] num" style={{ color: "var(--text-muted)" }}>
                      Ozon SKU {c.sku}
                    </div>
                  </div>
                  <div onClick={(e) => e.stopPropagation()}>
                    <select
                      aria-label="开发阶段"
                      value={c.stage}
                      onChange={(e) => void onUpdateCandidateStage(c.product_key, e.target.value)}
                      className="opaque-input rounded-full px-2.5 py-1 text-[11.5px]"
                    >
                      <option value="candidate">候选</option>
                      <option value="developing">开发中</option>
                      <option value="listed">已上架</option>
                    </select>
                  </div>
                  <div className="num text-[13px]">
                    {c.purchase_ceiling_cny != null ? `¥${c.purchase_ceiling_cny}` : "—"} /{" "}
                    {c.predicted_margin_pct != null ? `${c.predicted_margin_pct}%` : "—"}
                  </div>
                  <div>
                    <span
                      className="inline-block px-2.5 py-0.5 rounded-full text-[11.5px] font-medium"
                      style={{
                        background: "rgba(245, 158, 11, 0.14)",
                        color: "#b45309",
                      }}
                    >
                      点击关联 SKU
                    </span>
                  </div>
                </div>
              ))
            )}
          </>
        )}

        {poolTab === "developed" && (
          <>
            <div
              className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-10 px-3 text-[11.5px] font-medium"
              style={{ color: "var(--text-muted)", borderBottom: "1px solid var(--border-subtle)" }}
            >
              <div>商品名称 / SKU</div>
              <div>近30天实销 (预测)</div>
              <div>实测毛利 (预测)</div>
              <div>配对与反馈</div>
            </div>
            {developedItems.length === 0 ? (
              <div className="py-12 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                已开发池为空。在「候选池」关联店小秘 SKU 或 Ozon 产品 ID 后自动转入此处并开启 T+1 经营追踪。
              </div>
            ) : (
              developedItems.map((d) => (
                <div
                  key={d.product_key}
                  onClick={() => setSelectedDev(d)}
                  className="grid grid-cols-[2.2fr_1fr_1fr_0.9fr] items-center h-[64px] px-3 rounded-[10px] cursor-pointer transition-colors hover:bg-slate-500/5"
                  style={{ borderBottom: "1px solid var(--border-subtle)" }}
                >
                  <div className="min-w-0 pr-3">
                    <div className="text-[13.5px] font-medium truncate">
                      {d.title_zh || d.title_ru}
                    </div>
                    <div className="text-[11.5px] num" style={{ color: "var(--text-muted)" }}>
                      {d.dxm_sku_code || d.ozon_product_id || d.product_key}
                    </div>
                  </div>
                  <div className="num text-[13px]">
                    {d.actual_sales_30d ?? "—"} ({d.predicted_sales_30d ?? "—"})
                  </div>
                  <div className="num text-[13px]">
                    {d.actual_margin_pct != null ? `${d.actual_margin_pct}%` : "—"} (
                    {d.predicted_margin_pct != null ? `${d.predicted_margin_pct}%` : "—"})
                  </div>
                  <div>
                    <span
                      className="inline-block px-2.5 py-0.5 rounded-full text-[11.5px] font-medium"
                      style={
                        d.hit_status === "hit"
                          ? { background: "rgba(16, 185, 129, 0.14)", color: "#059669" }
                          : d.hit_status === "unpaired"
                            ? { background: "rgba(245, 158, 11, 0.14)", color: "#b45309" }
                            : { background: "rgba(59, 130, 246, 0.12)", color: "var(--accent-blue)" }
                      }
                    >
                      {d.hit_status === "hit"
                        ? "命中"
                        : d.hit_status === "unpaired"
                          ? "未配对"
                          : d.hit_status === "below"
                            ? "偏低"
                            : "追踪中"}
                    </span>
                  </div>
                </div>
              ))
            )}
          </>
        )}

        {poolTab === "passed" && (
          <>
            <div
              className="grid grid-cols-[2.2fr_1.1fr_0.9fr_0.8fr] items-center h-10 px-3 text-[11.5px] font-medium"
              style={{ color: "var(--text-muted)", borderBottom: "1px solid var(--border-subtle)" }}
            >
              <div>已淘汰商品</div>
              <div>淘汰理由</div>
              <div>决策日期</div>
              <div className="text-right">反悔恢复</div>
            </div>
            {passedPool.length === 0 ? (
              <div className="py-12 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                暂无淘汰商品记录。在「今日选品」点「不感兴趣」的商品会归档在此，随时可反悔恢复。
              </div>
            ) : (
              passedPool.map((p) => (
                <div
                  key={p.product_key}
                  className="grid grid-cols-[2.2fr_1.1fr_0.9fr_0.8fr] items-center min-h-[64px] py-2 px-3 rounded-[10px]"
                  style={{ borderBottom: "1px solid var(--border-subtle)" }}
                >
                  <div className="min-w-0 pr-3">
                    <div className="text-[13.5px] font-medium truncate">
                      {p.title_zh || p.title_ru}
                    </div>
                    <div className="text-[11.5px] num" style={{ color: "var(--text-muted)" }}>
                      Ozon SKU {p.sku}
                      {p.price_rub != null ? ` · ${Math.round(p.price_rub)} ₽` : ""}
                      {p.sales_30d != null ? ` · 月销 ${p.sales_30d}` : ""}
                    </div>
                  </div>
                  <div className="pr-2">
                    <span
                      className="inline-block px-2.5 py-0.5 rounded-full text-[11.5px] font-medium"
                      style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
                    >
                      {p.reason_label}
                    </span>
                    {p.reason_note && (
                      <div className="text-[11px] mt-0.5 truncate" style={{ color: "var(--text-muted)" }}>
                        {p.reason_note}
                      </div>
                    )}
                  </div>
                  <div className="num text-[12px]" style={{ color: "var(--text-muted)" }}>
                    {p.decided_at.slice(0, 10)}
                  </div>
                  <div className="text-right">
                    <button
                      type="button"
                      onClick={() => void onRestorePassed(p.product_key)}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] font-medium border-0 cursor-pointer"
                      style={{
                        background: "rgba(59, 130, 246, 0.12)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      <RotateCcw size={12} />
                      <span>恢复选品</span>
                    </button>
                  </div>
                </div>
              ))
            )}
          </>
        )}
      </div>

      {/* Right Frosted Inspector Drawer (Watch / Candidate / Developed) */}
      {(selectedWatch || selectedCand || selectedDev) && (
        <aside className="glass-sheet absolute top-3 right-3 bottom-3 w-[340px] rounded-2xl p-5 z-30 overflow-y-auto">
          <div className="flex items-center justify-between mb-4">
            <span className="text-[14px] font-semibold truncate pr-2">
              {selectedWatch?.title_zh ||
                selectedWatch?.title_ru ||
                selectedCand?.title_zh ||
                selectedCand?.title_ru ||
                selectedDev?.title_zh ||
                selectedDev?.title_ru}
            </span>
            <button
              type="button"
              onClick={closeInspector}
              className="w-7 h-7 rounded-full flex items-center justify-center cursor-pointer border-0 shrink-0"
              style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
            >
              <X size={14} />
            </button>
          </div>

          {selectedWatch && (
            <div className="flex flex-col gap-3">
              <div className="rounded-xl p-3" style={{ background: "var(--pill-bg)" }}>
                <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                  观察天数 / 较昨日变化
                </div>
                <div className="num text-[14px] font-semibold mt-0.5">
                  {selectedWatch.watch_days} 天 · 销量{" "}
                  {selectedWatch.delta_sales_pct != null
                    ? `${selectedWatch.delta_sales_pct >= 0 ? "+" : ""}${selectedWatch.delta_sales_pct}%`
                    : "无昨日对比"}
                </div>
              </div>
              <div className="flex flex-col gap-2 mt-2">
                <button
                  type="button"
                  onClick={async () => {
                    await onWatchAction(selectedWatch.product_key, "candidate");
                    closeInspector();
                  }}
                  className="w-full py-2 rounded-xl text-[13px] font-medium text-white border-0 cursor-pointer"
                  style={{ background: "var(--accent-emerald)" }}
                >
                  转入候选池
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await onWatchAction(selectedWatch.product_key, "research");
                    closeInspector();
                  }}
                  className="w-full py-2 rounded-xl text-[13px] font-medium text-white border-0 cursor-pointer"
                  style={{ background: "var(--accent-blue)" }}
                >
                  发起深度调研
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await onWatchAction(selectedWatch.product_key, "pass");
                    closeInspector();
                  }}
                  className="w-full py-2 rounded-xl text-[13px] font-medium border-0 cursor-pointer"
                  style={{ background: "rgba(239, 68, 68, 0.12)", color: "var(--accent-red)" }}
                >
                  移出观察（不感兴趣）
                </button>
              </div>
            </div>
          )}

          {selectedCand && (
            <div className="flex flex-col gap-3">
              <div className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
                在店小秘建品或 Ozon 上架后，关联以下任意 ID 即可转入「已开发池」并自动追踪 T+1 实测经营数据：
              </div>
              <label className="flex flex-col gap-1 text-[12px]">
                <span style={{ color: "var(--text-muted)" }}>店小秘商品 SKU（skuCode）</span>
                <input
                  type="text"
                  value={linkDxmSku}
                  onChange={(e) => setLinkDxmSku(e.target.value)}
                  placeholder="例如：SKU-A12"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
              </label>
              <label className="flex flex-col gap-1 text-[12px]">
                <span style={{ color: "var(--text-muted)" }}>Ozon 产品 ID（productId）</span>
                <input
                  type="text"
                  value={linkOzonId}
                  onChange={(e) => setLinkOzonId(e.target.value)}
                  placeholder="例如：1782345678"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
              </label>
              <button
                type="button"
                disabled={linking || (!linkDxmSku.trim() && !linkOzonId.trim())}
                onClick={() => void handleLinkSubmit()}
                className="mt-1 inline-flex items-center justify-center gap-2 py-2.5 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer disabled:opacity-45"
                style={{ background: "var(--accent-emerald)" }}
              >
                <Link2 size={14} />
                <span>关联并转入已开发池</span>
              </button>
            </div>
          )}

          {selectedDev && (
            <div className="flex flex-col gap-2.5">
              {!selectedDev.is_paired && (
                <div
                  className="rounded-xl p-3 text-[12px]"
                  style={{
                    background: "rgba(245, 158, 11, 0.12)",
                    border: "1px solid rgba(245, 158, 11, 0.25)",
                  }}
                >
                  店小秘在线产品尚未与仓库商品 SKU 配对，暂缺真实采购成本。请前往店小秘后台完成配对，下次同步后自动核算毛利。
                </div>
              )}

              {[
                ["30天实销 / 预测", `${selectedDev.actual_sales_30d ?? "—"} / ${selectedDev.predicted_sales_30d ?? "—"} 件`],
                ["实测毛利 / 预测", `${selectedDev.actual_margin_pct != null ? `${selectedDev.actual_margin_pct}%` : "—"} / ${selectedDev.predicted_margin_pct != null ? `${selectedDev.predicted_margin_pct}%` : "—"}`],
                ["首单天数", selectedDev.first_order_days != null ? `上架第 ${selectedDev.first_order_days} 天` : "—"],
                ["退款率", selectedDev.refund_rate_pct != null ? `${selectedDev.refund_rate_pct}%` : "—"],
                ["实测广告占比 (DRR)", selectedDev.actual_ad_drr_pct != null ? `${selectedDev.actual_ad_drr_pct.toFixed(1)}%` : "—"],
                ["仓库可用库存", selectedDev.available_stock != null ? `${selectedDev.available_stock} 件` : "—"],
              ].map(([k, v]) => (
                <div
                  key={String(k)}
                  className="rounded-[10px] px-3 py-2.5"
                  style={{ background: "var(--pill-bg)" }}
                >
                  <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    {k}
                  </div>
                  <div className="num text-[14px] font-semibold mt-0.5">{v}</div>
                </div>
              ))}
            </div>
          )}
        </aside>
      )}
    </div>
  );
};
