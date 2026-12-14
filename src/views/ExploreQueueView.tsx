import React, { useEffect, useState, useCallback, useRef } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import {
  ExternalLink,
  ImageOff,
  Star,
  Sparkles,
  Sun,
  Moon,
  Filter,
  TrendingUp,
  X,
  RotateCcw,
  ChevronLeft,
  ChevronRight,
  AlertCircle,
} from "lucide-react";
import {
  PASS_REASONS,
  type DecisionInput,
  type ExploreCardItem,
  type TodayQueueResponse,
} from "../types/api";
import { openExternalUrl, resolveImageSrc } from "../lib/tauri";

interface ExploreQueueViewProps {
  queue: TodayQueueResponse | null;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  onDecide: (input: DecisionInput) => Promise<void>;
  onUndo: () => Promise<void>;
  onLoadSample: () => Promise<void>;
  onJumpToPools: () => void;
  onJumpToResearch: () => void;
}

const TIER_LABELS: Record<string, string> = {
  main: "主推",
  early: "提前布局",
  secondary: "次推",
  watch: "观察",
};

const SCORE_DIMS: { key: keyof NonNullable<ExploreCardItem["scores"]>; label: string }[] = [
  { key: "demand", label: "需求规模" },
  { key: "trend", label: "增长趋势" },
  { key: "comp", label: "竞争空间" },
  { key: "proof", label: "先例验证" },
  { key: "after", label: "售后风险" },
  { key: "window", label: "时间窗口" },
  { key: "ship", label: "物流合规" },
];

export const ExploreQueueView: React.FC<ExploreQueueViewProps> = ({
  queue,
  theme,
  onToggleTheme,
  onDecide,
  onUndo,
  onLoadSample,
  onJumpToPools,
  onJumpToResearch,
}) => {
  const items = queue?.items ?? [];
  const current = items[0] ?? null;

  const [imgIdx, setImgIdx] = useState(0);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [passOpen, setPassOpen] = useState(false);
  const [showOtherInput, setShowOtherInput] = useState(false);
  const [otherNote, setOtherNote] = useState("");
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [failedImgs, setFailedImgs] = useState<Record<string, boolean>>({});
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setImgIdx(0);
    setPassOpen(false);
    setShowOtherInput(false);
    setOtherNote("");
  }, [current?.product_key]);

  // Preload next card's first image for instant switching (Section 11.5.2)
  useEffect(() => {
    const next = items[1];
    if (!next) return;
    const src = resolveImageSrc(next.cached_images[0], next.image_urls[0]);
    if (src) {
      const img = new Image();
      img.src = src;
    }
  }, [items]);

  const showUndoToast = useCallback((msg: string) => {
    setToastMsg(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToastMsg(null), 5000);
  }, []);

  const handleAction = useCallback(
    async (
      action: DecisionInput["action"],
      reasonCode?: string,
      reasonNote?: string,
      toastLabel?: string
    ) => {
      if (!current || submitting) return;
      setSubmitting(true);
      try {
        await onDecide({
          product_key: current.product_key,
          action,
          reason_code: reasonCode ?? null,
          reason_note: reasonNote ?? null,
        });
        setPassOpen(false);
        setShowOtherInput(false);
        setOtherNote("");
        const shortName = (current.title_zh || current.title_ru).slice(0, 14);
        showUndoToast(`已${toastLabel ?? action}：${shortName}`);
      } finally {
        setSubmitting(false);
      }
    },
    [current, onDecide, showUndoToast, submitting]
  );

  const handleUndo = useCallback(async () => {
    await onUndo();
    setToastMsg(null);
  }, [onUndo]);

  const handleOtherSubmit = useCallback(async () => {
    const trimmed = otherNote.trim();
    if (!trimmed) return;
    await handleAction("pass", "other", trimmed, `标记不感兴趣（${trimmed.slice(0, 8)}）`);
  }, [handleAction, otherNote]);

  // Full keyboard single-handed flow (Section 11.5.1)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (document.activeElement?.tagName || "").toUpperCase();
      if (tag === "INPUT" || tag === "TEXTAREA") {
        if (e.key === "Escape") {
          setPassOpen(false);
          setShowOtherInput(false);
        }
        return;
      }

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        void handleUndo();
        return;
      }

      if (e.key === "Escape") {
        setSheetOpen(false);
        setPassOpen(false);
        setShowOtherInput(false);
        return;
      }

      if (!current) return;

      // When pass popover is open, keys 1-7 immediately submit preset reasons
      if (passOpen && !showOtherInput) {
        const num = Number(e.key);
        if (num >= 1 && num <= 7) {
          e.preventDefault();
          const reason = PASS_REASONS[num - 1];
          void handleAction("pass", reason.code, undefined, `不感兴趣（${reason.label}）`);
          return;
        }
      }

      const key = e.key.toLowerCase();
      if (e.code === "Space" || key === "i") {
        e.preventDefault();
        setSheetOpen((v) => !v);
      } else if (key === "1" || key === "x") {
        e.preventDefault();
        setPassOpen((v) => !v);
      } else if (key === "2" || key === "w") {
        e.preventDefault();
        void handleAction("watch", undefined, undefined, "加入观察池");
      } else if (key === "3" || key === "r") {
        e.preventDefault();
        void handleAction("research", undefined, undefined, "加入深度调研队列");
      } else if (key === "4" || key === "c") {
        e.preventDefault();
        void handleAction("candidate", undefined, undefined, "加入候选池");
      } else if (e.key === "ArrowLeft") {
        const count = Math.max(current.cached_images.length, current.image_urls.length);
        if (count > 1) setImgIdx((i) => (i - 1 + count) % count);
      } else if (e.key === "ArrowRight") {
        const count = Math.max(current.cached_images.length, current.image_urls.length);
        if (count > 1) setImgIdx((i) => (i + 1) % count);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [current, handleAction, handleUndo, passOpen, showOtherInput]);

  const totalToday = (queue?.decided_today ?? 0) + items.length;
  const currentNum = totalToday > 0 ? Math.min((queue?.decided_today ?? 0) + 1, totalToday) : 0;
  const progressPct = totalToday > 0 ? Math.round((currentNum / totalToday) * 100) : 100;

  const mediaUrls = current
    ? Array.from(
        new Set([
          ...current.cached_images.map((p) => resolveImageSrc(p, undefined) || ""),
          ...current.image_urls,
        ])
      ).filter(Boolean)
    : [];
  const activeImgSrc = mediaUrls[imgIdx] ?? null;
  const imgBroken = activeImgSrc ? !!failedImgs[activeImgSrc] : true;

  return (
    <div className="relative flex-1 flex flex-col px-7 pt-4 pb-5 overflow-hidden">
      {/* Minimal Top Bar */}
      <header className="flex items-center justify-between mb-3 shrink-0" data-tauri-drag-region>
        <div className="flex items-center gap-3">
          <span className="num text-[12.5px] font-medium" style={{ color: "var(--text-secondary)" }}>
            {items.length > 0
              ? `第 ${currentNum} / ${totalToday} 张`
              : queue?.run_date
                ? `今日队列已清空（${queue.run_date}）`
                : "等待今日推荐"}
          </span>
          <div
            className="w-32 h-1 rounded-full overflow-hidden"
            style={{ background: "var(--bar-track)" }}
          >
            <div
              className="h-full rounded-full transition-all duration-300"
              style={{
                width: `${progressPct}%`,
                background: "var(--text-primary)",
              }}
            />
          </div>
          {queue && items.length > 0 && (
            <span className="num text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              图片率 {queue.image_display_rate_pct}%
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          {/* Funnel Modal Trigger */}
          {queue?.funnel && (
            <Dialog.Root>
              <Dialog.Trigger asChild>
                <button
                  type="button"
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer transition-colors"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <Filter size={13} strokeWidth={1.5} />
                  <span>筛选漏斗</span>
                </button>
              </Dialog.Trigger>
              <Dialog.Portal>
                <Dialog.Overlay className="fixed inset-0 bg-black/20 backdrop-blur-[2px] z-40" />
                <Dialog.Content className="glass-sheet fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[520px] max-w-[92vw] rounded-2xl p-6 z-50">
                  <div className="flex items-center justify-between mb-4">
                    <Dialog.Title className="text-[15px] font-semibold">
                      今日选品漏斗与已否决热门品
                    </Dialog.Title>
                    <Dialog.Close className="p-1 rounded-full cursor-pointer border-0 bg-transparent">
                      <X size={16} />
                    </Dialog.Close>
                  </div>
                  <div className="grid grid-cols-3 gap-2.5 mb-4">
                    {[
                      ["命中类目", queue.funnel.categories],
                      ["初筛商品", queue.funnel.products],
                      ["人工复核", queue.funnel.reviewed],
                      ["候选池", queue.funnel.candidates],
                      ["查词数", queue.funnel.keywords_checked],
                      ["最终入选", queue.funnel.selected],
                    ].map(([k, v]) => (
                      <div
                        key={String(k)}
                        className="rounded-xl p-3"
                        style={{ background: "var(--pill-bg)" }}
                      >
                        <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                          {k}
                        </div>
                        <div className="num text-[17px] font-semibold mt-0.5">{v ?? "—"}</div>
                      </div>
                    ))}
                  </div>
                  {queue.rejected_hot.length > 0 && (
                    <div>
                      <div
                        className="text-[11.5px] font-semibold mb-2"
                        style={{ color: "var(--text-muted)" }}
                      >
                        已否决的热门品类
                      </div>
                      <div className="flex flex-col gap-2 max-h-48 overflow-y-auto">
                        {queue.rejected_hot.map((r, i) => (
                          <div
                            key={i}
                            className="rounded-xl p-3 text-[12.5px]"
                            style={{ background: "var(--pill-bg)" }}
                          >
                            <div className="font-medium">
                              {r.category}{" "}
                              <span style={{ color: "var(--text-muted)" }}>· {r.evidence}</span>
                            </div>
                            <div className="text-[12px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
                              {r.reason}
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </Dialog.Content>
              </Dialog.Portal>
            </Dialog.Root>
          )}

          {/* Monday Market Insight Modal Trigger */}
          {queue?.insight && (
            <Dialog.Root>
              <Dialog.Trigger asChild>
                <button
                  type="button"
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer transition-colors"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <TrendingUp size={13} strokeWidth={1.5} />
                  <span>周一市场洞察</span>
                </button>
              </Dialog.Trigger>
              <Dialog.Portal>
                <Dialog.Overlay className="fixed inset-0 bg-black/20 backdrop-blur-[2px] z-40" />
                <Dialog.Content className="glass-sheet fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[620px] max-w-[92vw] max-h-[82vh] overflow-y-auto rounded-2xl p-6 z-50">
                  <div className="flex items-center justify-between mb-3">
                    <Dialog.Title className="text-[15px] font-semibold">
                      Ozon 市场洞察
                    </Dialog.Title>
                    <Dialog.Close className="p-1 rounded-full cursor-pointer border-0 bg-transparent">
                      <X size={16} />
                    </Dialog.Close>
                  </div>
                  <h3 className="text-[17px] font-semibold mb-1.5">
                    {String((queue.insight as any).headline || "")}
                  </h3>
                  <p className="text-[13px] mb-4" style={{ color: "var(--text-secondary)" }}>
                    {String((queue.insight as any).subline || "")}
                  </p>
                  {Array.isArray((queue.insight as any).kpis) && (
                    <div className="grid grid-cols-2 gap-2.5 mb-4">
                      {((queue.insight as any).kpis as any[]).map((k, i) => (
                        <div
                          key={i}
                          className="rounded-xl p-3"
                          style={{ background: "var(--pill-bg)" }}
                        >
                          <div className="num text-[18px] font-semibold">{k.value}</div>
                          <div className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                            {k.label}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                  {Array.isArray((queue.insight as any).watch_signals) && (
                    <div>
                      <div
                        className="text-[11.5px] font-semibold mb-2"
                        style={{ color: "var(--text-muted)" }}
                      >
                        持续跟踪信号
                      </div>
                      <ul className="list-disc pl-5 text-[13px] flex flex-col gap-1" style={{ color: "var(--text-secondary)" }}>
                        {((queue.insight as any).watch_signals as string[]).map((s, i) => (
                          <li key={i}>{s}</li>
                        ))}
                      </ul>
                    </div>
                  )}
                </Dialog.Content>
              </Dialog.Portal>
            </Dialog.Root>
          )}

          {/* Theme Toggle */}
          <button
            type="button"
            onClick={onToggleTheme}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer transition-colors"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {theme === "light" ? <Moon size={13} /> : <Sun size={13} />}
            <span>{theme === "light" ? "深色玻璃" : "浅色玻璃"}</span>
          </button>
        </div>
      </header>

      {/* Center Stage: Single-Focus Hero Card or Empty Completion Card */}
      <div className="flex-1 flex items-center justify-center pb-14 min-h-0">
        {current ? (
          <article
            key={current.product_key}
            className="glass-l2 animate-card w-full max-w-[900px] min-h-[420px] rounded-[22px] p-6 grid grid-cols-[46%_1fr] gap-7 items-stretch"
          >
            {/* Left Media Box (Opaque boundary #F6F8FB / #1C2432) */}
            <div className="opaque-media relative rounded-2xl flex items-center justify-center overflow-hidden min-h-[360px]">
              {/* Single Top-Left Status Capsule */}
              <span
                className="absolute top-3 left-3 z-10 px-2.5 py-1 rounded-full text-[11.5px] font-semibold backdrop-blur-md"
                style={{
                  background:
                    theme === "dark"
                      ? "rgba(30, 38, 52, 0.88)"
                      : "rgba(255, 255, 255, 0.88)",
                  color: current.is_watchlisted
                    ? theme === "dark"
                      ? "#fbbf24"
                      : "#92400e"
                    : theme === "dark"
                      ? "#34d399"
                      : "#065f46",
                  border: current.is_watchlisted
                    ? "1px solid rgba(245, 158, 11, 0.30)"
                    : "1px solid rgba(16, 185, 129, 0.28)",
                }}
              >
                {current.is_watchlisted
                  ? `★ 观察${
                      current.delta_sales_pct != null
                        ? ` · 较昨日 ${current.delta_sales_pct >= 0 ? "+" : ""}${current.delta_sales_pct}%`
                        : ""
                    }`
                  : `${TIER_LABELS[current.tier] ?? current.tier} · ${
                      current.seller_type === "cross_border" ? "跨境新链接" : "标杆"
                    }`}
              </span>

              {activeImgSrc && !imgBroken ? (
                <img
                  src={activeImgSrc}
                  alt={current.title_zh || current.title_ru}
                  className="w-full h-full object-contain p-4 max-h-[380px]"
                  onError={() =>
                    setFailedImgs((prev) => ({ ...prev, [activeImgSrc]: true }))
                  }
                />
              ) : (
                <div
                  className="flex flex-col items-center justify-center gap-2"
                  style={{ color: "var(--text-muted)" }}
                >
                  <ImageOff size={36} strokeWidth={1.3} />
                  <span className="text-[12px]">缺图</span>
                </div>
              )}

              {/* Carousel controls */}
              {mediaUrls.length > 1 && (
                <>
                  <button
                    type="button"
                    aria-label="上一张图片"
                    onClick={() =>
                      setImgIdx((i) => (i - 1 + mediaUrls.length) % mediaUrls.length)
                    }
                    className="absolute left-2.5 top-1/2 -translate-y-1/2 w-7 h-7 rounded-full flex items-center justify-center cursor-pointer border-0"
                    style={{ background: "rgba(15, 23, 42, 0.16)", color: "#fff" }}
                  >
                    <ChevronLeft size={15} />
                  </button>
                  <button
                    type="button"
                    aria-label="下一张图片"
                    onClick={() => setImgIdx((i) => (i + 1) % mediaUrls.length)}
                    className="absolute right-2.5 top-1/2 -translate-y-1/2 w-7 h-7 rounded-full flex items-center justify-center cursor-pointer border-0"
                    style={{ background: "rgba(15, 23, 42, 0.16)", color: "#fff" }}
                  >
                    <ChevronRight size={15} />
                  </button>
                  <div
                    className="absolute bottom-3 left-1/2 -translate-x-1/2 flex gap-1.5 px-2.5 py-1.5 rounded-full backdrop-blur-md"
                    style={{ background: "rgba(15, 23, 42, 0.18)" }}
                  >
                    {mediaUrls.map((_, i) => (
                      <button
                        key={i}
                        type="button"
                        onClick={() => setImgIdx(i)}
                        className="h-1.5 rounded-full transition-all border-0 cursor-pointer"
                        style={{
                          width: i === imgIdx ? 16 : 6,
                          background: i === imgIdx ? "#fff" : "rgba(255,255,255,0.55)",
                        }}
                      />
                    ))}
                  </div>
                </>
              )}
            </div>

            {/* Right Low-Density Information Column (5 groups max) */}
            <div className="flex flex-col justify-between py-1 min-w-0">
              <div>
                <h1 className="text-[20px] font-semibold leading-[1.35] tracking-[-0.01em] line-clamp-2 mb-1.5">
                  {current.title_zh || current.title_ru}
                </h1>

                <div
                  className="flex items-center gap-2 text-[12.5px] mb-5"
                  style={{ color: "var(--text-muted)" }}
                >
                  <span className="truncate">{current.title_ru}</span>
                  {current.ozon_url && (
                    <button
                      type="button"
                      onClick={() => void openExternalUrl(current.ozon_url!)}
                      className="inline-flex items-center gap-1 shrink-0 px-2 py-0.5 rounded-md text-[11.5px] cursor-pointer border-0"
                      style={{
                        background: "var(--pill-bg)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      <span>Ozon</span>
                      <ExternalLink size={11} />
                    </button>
                  )}
                </div>

                {/* 3 Core KPIs */}
                <div
                  className="grid grid-cols-3 gap-3 py-3.5 mb-4"
                  style={{
                    borderTop: "1px solid var(--border-subtle)",
                    borderBottom: "1px solid var(--border-subtle)",
                  }}
                >
                  <div>
                    <div className="text-[11.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      售价
                    </div>
                    <div className="num text-[17.5px] font-semibold">
                      {current.price_rub != null
                        ? `${Math.round(current.price_rub).toLocaleString()} ₽`
                        : "—"}
                    </div>
                    <div className="num text-[11.5px]" style={{ color: "var(--text-secondary)" }}>
                      {current.price_cny != null ? `≈ ¥${current.price_cny}` : "—"}
                    </div>
                  </div>

                  <div>
                    <div className="text-[11.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      30天销量
                    </div>
                    <div className="num text-[17.5px] font-semibold">
                      {current.sales_30d != null ? current.sales_30d.toLocaleString() : "—"}
                    </div>
                    <div
                      className="num text-[11.5px]"
                      style={{
                        color:
                          (current.sales_growth_pct ?? 0) >= 0
                            ? "var(--accent-emerald)"
                            : "var(--accent-red)",
                      }}
                    >
                      {current.sales_growth_pct != null
                        ? `${current.sales_growth_pct >= 0 ? "↑ +" : "↓ "}${current.sales_growth_pct}%`
                        : "—"}
                    </div>
                  </div>

                  <div>
                    <div className="text-[11.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      预估毛利
                    </div>
                    <div className="num text-[17.5px] font-semibold">
                      {current.gross_margin_pct != null ? `${current.gross_margin_pct}%` : "—"}
                    </div>
                    <div className="num text-[11.5px]" style={{ color: "var(--text-secondary)" }}>
                      {current.purchase_ceiling_cny != null
                        ? `采购上限 ¥${current.purchase_ceiling_cny}`
                        : "待测算"}
                    </div>
                  </div>
                </div>

                {/* Resurfaced / Incomplete / Overdue Subtle Hints */}
                {current.resurfaced_reason && (
                  <div
                    className="inline-flex items-center gap-1.5 text-[11.5px] px-2.5 py-1 rounded-lg mb-2.5"
                    style={{
                      background: "rgba(59, 130, 246, 0.10)",
                      color: "var(--accent-blue)",
                    }}
                  >
                    <Sparkles size={12} />
                    <span>数据显著变化：{current.resurfaced_reason}</span>
                  </div>
                )}

                {current.data_incomplete && (
                  <div
                    className="inline-flex items-center gap-1.5 text-[11.5px] px-2.5 py-1 rounded-lg mb-2.5 ml-1"
                    style={{
                      background: "rgba(245, 158, 11, 0.12)",
                      color: "var(--accent-amber)",
                    }}
                  >
                    <AlertCircle size={12} />
                    <span>数据不完整</span>
                  </div>
                )}

                {/* Single-line Core Reason */}
                <div className="mb-4">
                  <div
                    className="text-[11px] uppercase tracking-[0.05em] mb-1.5"
                    style={{ color: "var(--text-muted)" }}
                  >
                    入选理由
                  </div>
                  <p
                    className="text-[13.5px] leading-[1.55]"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {current.reasons[0] || "由每日选品漏斗自动筛选进入队列。"}
                  </p>
                  {current.watch_overdue && (
                    <p
                      className="text-[12px] mt-1.5 font-medium"
                      style={{ color: "var(--accent-amber)" }}
                    >
                      已持续观察 {current.watch_days} 天，建议尽快转入深度调研或做出决策。
                    </p>
                  )}
                </div>
              </div>

              <button
                type="button"
                onClick={() => setSheetOpen(true)}
                className="self-start inline-flex items-center gap-2 px-3 py-2 rounded-[10px] text-[12.5px] font-medium cursor-pointer transition-colors"
                style={{
                  background: "var(--pill-bg)",
                  border: "1px solid var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <span>展开完整数据与 7 维评分</span>
                <span className="kbd">Space</span>
              </button>
            </div>
          </article>
        ) : (
          /* Minimalist Queue Empty / Completion Card */
          <div className="glass-l2 rounded-[22px] p-10 max-w-[460px] w-full text-center">
            <div
              className="w-12 h-12 rounded-2xl mx-auto mb-4 flex items-center justify-center"
              style={{
                background: "rgba(16, 185, 129, 0.12)",
                color: "var(--accent-emerald)",
              }}
            >
              <Sparkles size={22} />
            </div>
            <h2 className="text-[18px] font-semibold mb-2">
              {queue?.decided_today ? "今日推荐已全部处理完" : "等待每日选品推送"}
            </h2>
            <p className="text-[13.5px] leading-relaxed mb-6" style={{ color: "var(--text-secondary)" }}>
              {queue?.decided_today
                ? `今天共完成 ${queue.decided_today} 条决策。你可以前往候选池推进开发，或在深度调研查看异步报告。`
                : "每天 07:30 Antigravity 定时任务会通过 MCP 写入当日标杆产品，也可先载入演示样本体验完整交互。"}
            </p>
            <div className="flex items-center justify-center gap-2.5 flex-wrap">
              <button
                type="button"
                onClick={onJumpToPools}
                className="px-4 py-2 rounded-xl text-[13px] font-medium cursor-pointer border-0"
                style={{
                  background: "rgba(16, 185, 129, 0.15)",
                  color: theme === "dark" ? "#34d399" : "#059669",
                }}
              >
                查看选品池
              </button>
              <button
                type="button"
                onClick={onJumpToResearch}
                className="px-4 py-2 rounded-xl text-[13px] font-medium cursor-pointer"
                style={{
                  background: "var(--pill-bg)",
                  border: "1px solid var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                查看深度调研
              </button>
              {!queue?.run_date && (
                <button
                  type="button"
                  onClick={() => void onLoadSample()}
                  className="px-4 py-2 rounded-xl text-[13px] font-medium cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  载入演示样本
                </button>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Bottom Centered Floating 4-Button Decision Dock */}
      {current && (
        <div className="absolute bottom-5 left-1/2 -translate-x-1/2 flex flex-col items-center z-20">
          {/* 2-Click Pass Reason Popover */}
          {passOpen && (
            <div
              role="dialog"
              aria-label="不感兴趣理由"
              className="glass-sheet absolute bottom-[62px] -left-6 w-[360px] rounded-2xl p-4 flex flex-col gap-2.5"
            >
              <div className="text-[12.5px] font-semibold">
                选择「不感兴趣」理由（点击或按 1–7 即刻提交）
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                {PASS_REASONS.map((r, i) => (
                  <button
                    key={r.code}
                    type="button"
                    onClick={() => {
                      if (r.code === "other") {
                        setShowOtherInput(true);
                      } else {
                        void handleAction(
                          "pass",
                          r.code,
                          undefined,
                          `不感兴趣（${r.label}）`
                        );
                      }
                    }}
                    className="flex items-center justify-between px-2.5 py-2 rounded-[9px] text-[12px] text-left cursor-pointer transition-colors"
                    style={{
                      background: "var(--pill-bg)",
                      border: "1px solid var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    <span>{r.label}</span>
                    {i < 7 && <span className="kbd">{i + 1}</span>}
                  </button>
                ))}
              </div>

              {showOtherInput && (
                <div className="flex gap-1.5 mt-1">
                  <input
                    type="text"
                    autoFocus
                    value={otherNote}
                    onChange={(e) => setOtherNote(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleOtherSubmit();
                    }}
                    placeholder="请填写具体原因（必填）..."
                    className="opaque-input flex-1 px-2.5 py-1.5 rounded-[9px] text-[12px]"
                  />
                  <button
                    type="button"
                    disabled={!otherNote.trim()}
                    onClick={() => void handleOtherSubmit()}
                    className="px-3 py-1.5 rounded-[9px] text-[12px] font-medium text-white border-0 cursor-pointer disabled:opacity-45"
                    style={{ background: "var(--accent-red)" }}
                  >
                    提交
                  </button>
                </div>
              )}
            </div>
          )}

          <div className="glass-dock flex items-center gap-2 p-2 rounded-2xl">
            <button
              type="button"
              disabled={submitting}
              onClick={() => setPassOpen((v) => !v)}
              className="inline-flex items-center gap-2 px-3.5 py-2 rounded-[11px] text-[13px] font-medium cursor-pointer border-0 transition-all hover:bg-red-500/10"
              style={{ color: "var(--accent-red)", background: "transparent" }}
            >
              <span>不感兴趣</span>
              <span className="kbd">1</span>
            </button>

            <button
              type="button"
              disabled={submitting}
              onClick={() => void handleAction("watch", undefined, undefined, "加入观察池")}
              className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-[11px] text-[13px] font-medium cursor-pointer border-0 transition-all hover:bg-amber-500/12"
              style={{ color: "var(--text-primary)", background: "transparent" }}
            >
              <Star size={14} strokeWidth={1.6} style={{ color: "var(--accent-amber)" }} />
              <span>观察</span>
              <span className="kbd">2</span>
            </button>

            <button
              type="button"
              disabled={submitting}
              onClick={() =>
                void handleAction("research", undefined, undefined, "加入深度调研队列")
              }
              className="inline-flex items-center gap-2 px-3.5 py-2 rounded-[11px] text-[13px] font-medium cursor-pointer border-0 transition-all hover:bg-blue-500/12"
              style={{ color: "var(--text-primary)", background: "transparent" }}
            >
              <span>深度调研</span>
              <span className="kbd">3</span>
            </button>

            <button
              type="button"
              disabled={submitting}
              onClick={() => void handleAction("candidate", undefined, undefined, "加入候选池")}
              className="inline-flex items-center gap-2 px-4 py-2 rounded-[11px] text-[13px] font-semibold cursor-pointer transition-all"
              style={{
                background: "rgba(16, 185, 129, 0.14)",
                color: theme === "dark" ? "#34d399" : "#059669",
                border: "1px solid rgba(16, 185, 129, 0.25)",
              }}
            >
              <span>加入候选</span>
              <span className="kbd">4</span>
            </button>
          </div>
        </div>
      )}

      {/* 5-Second Floating Undo Toast */}
      {toastMsg && (
        <div
          role="status"
          className="glass-sheet absolute bottom-5 left-5 px-4 py-2.5 rounded-xl flex items-center gap-3 text-[12.5px] z-25"
        >
          <span>{toastMsg}</span>
          <button
            type="button"
            onClick={() => void handleUndo()}
            className="inline-flex items-center gap-1 font-semibold border-0 bg-transparent cursor-pointer"
            style={{ color: "var(--accent-blue)" }}
          >
            <RotateCcw size={12} />
            <span>撤销 (Ctrl+Z)</span>
          </button>
        </div>
      )}

      {/* L2 Right Frosted Detail Sheet */}
      {current && (
        <aside
          aria-label="完整数据与评分细节"
          className="glass-sheet absolute top-3 right-3 bottom-3 w-[368px] rounded-[18px] p-5 z-30 overflow-y-auto transition-all duration-240"
          style={{
            transform: sheetOpen ? "translateX(0)" : "translateX(400px)",
            opacity: sheetOpen ? 1 : 0,
            pointerEvents: sheetOpen ? "auto" : "none",
          }}
        >
          <div className="flex items-center justify-between mb-4">
            <span className="text-[14px] font-semibold">完整数据与评分细节</span>
            <button
              type="button"
              onClick={() => setSheetOpen(false)}
              className="w-7 h-7 rounded-full flex items-center justify-center cursor-pointer border-0"
              style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
            >
              <X size={14} />
            </button>
          </div>

          {current.scores && (
            <div className="mb-4">
              <div
                className="text-[11px] font-semibold uppercase tracking-[0.05em] mb-2.5"
                style={{ color: "var(--text-muted)" }}
              >
                7 维综合评分 · <span className="num">{current.total_score.toFixed(1)} / 5.0</span>
              </div>
              {SCORE_DIMS.map((d) => {
                const v = current.scores![d.key] ?? 0;
                return (
                  <div
                    key={d.key}
                    className="grid grid-cols-[72px_1fr_28px] items-center gap-2 mb-2 text-[12px]"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    <span>{d.label}</span>
                    <div
                      className="h-1.5 rounded-full overflow-hidden"
                      style={{ background: "var(--bar-track)" }}
                    >
                      <div
                        className="h-full rounded-full"
                        style={{
                          width: `${Math.min(100, (v / 5) * 100)}%`,
                          background: "var(--accent-blue)",
                        }}
                      />
                    </div>
                    <span className="num text-right">{v.toFixed(1)}</span>
                  </div>
                );
              })}
            </div>
          )}

          <div
            className="text-[11px] font-semibold uppercase tracking-[0.05em] mb-2"
            style={{ color: "var(--text-muted)" }}
          >
            核心词与物流参数
          </div>
          <div className="grid grid-cols-2 gap-2 mb-4">
            {[
              [
                "核心词月搜",
                current.core_keyword?.monthly_searches != null
                  ? current.core_keyword.monthly_searches.toLocaleString()
                  : "—",
              ],
              [
                "市场空间 / 集中度",
                current.core_keyword?.market_space != null
                  ? `${current.core_keyword.market_space} / ${current.core_keyword.concentration_pct ?? "—"}%`
                  : "—",
              ],
              [
                "物流档位",
                current.est
                  ? `${current.est.logistics_group} · ¥${current.est.logistics_cny}`
                  : "—",
              ],
              [
                "评分 / 评论",
                `${current.rating ?? "—"} ★ · ${current.reviews ?? "—"} 评`,
              ],
              [
                "包装重 / 上架日",
                `${current.weight_g ?? "—"}g · ${current.launch_date ?? "—"}`,
              ],
              [
                "退货率 / 履约",
                `${current.core_keyword?.return_rate_pct ?? "—"}% · ${current.fulfillment ?? "realFBS"}`,
              ],
            ].map(([k, v]) => (
              <div
                key={String(k)}
                className="rounded-[10px] p-2.5"
                style={{ background: "var(--pill-bg)" }}
              >
                <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                  {k}
                </div>
                <div className="num text-[12.5px] font-semibold mt-0.5 truncate">{v}</div>
              </div>
            ))}
          </div>

          {current.long_tail.length > 0 && (
            <div className="mb-4">
              <div
                className="text-[11px] font-semibold uppercase tracking-[0.05em] mb-2"
                style={{ color: "var(--text-muted)" }}
              >
                高增长长尾词
              </div>
              <div className="flex flex-col gap-1.5">
                {current.long_tail.map((lt, i) => (
                  <div
                    key={i}
                    className="flex items-center justify-between rounded-lg px-2.5 py-1.5 text-[12px]"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <span className="truncate">{lt.zh || lt.ru}</span>
                    <span className="num font-medium" style={{ color: "var(--accent-emerald)" }}>
                      {lt.growth_pct != null ? `+${lt.growth_pct}%` : "—"}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {current.risks.length > 0 && (
            <div className="mb-3">
              <div
                className="text-[11px] font-semibold uppercase tracking-[0.05em] mb-2"
                style={{ color: "var(--text-muted)" }}
              >
                风险与测算提示
              </div>
              <div
                className="rounded-xl p-3 text-[12px] leading-relaxed flex flex-col gap-1.5"
                style={{
                  background: "rgba(245, 158, 11, 0.10)",
                  border: "1px solid rgba(245, 158, 11, 0.22)",
                  color: "var(--text-secondary)",
                }}
              >
                {current.risks.map((r, i) => (
                  <div key={i}>• {r}</div>
                ))}
              </div>
            </div>
          )}

          {current.feedback_adjustments.length > 0 && (
            <div>
              <div
                className="text-[11px] font-semibold uppercase tracking-[0.05em] mb-2"
                style={{ color: "var(--text-muted)" }}
              >
                历史反馈校准说明
              </div>
              <div
                className="rounded-xl p-3 text-[12px] leading-relaxed"
                style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
              >
                {current.feedback_adjustments.map((f, i) => (
                  <div key={i}>• {f}</div>
                ))}
              </div>
            </div>
          )}
        </aside>
      )}
    </div>
  );
};
