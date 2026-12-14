import React, { useEffect, useMemo, useState, useCallback, useRef } from "react";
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
  LayoutGrid,
  List,
  Copy,
  Download,
  Microscope,
  Eye,
  Info,
  Archive,
} from "lucide-react";
import {
  DECISION_LABELS,
  PASS_REASONS,
  TIER_LABELS,
  type DecisionInput,
  type ExploreCardItem,
  type TodayQueueResponse,
} from "../types/api";
import { api, openExternalUrl, resolveImageSrc } from "../lib/tauri";
import { ProductDetailDrawer } from "../components/ProductDetailDrawer";

interface ExploreQueueViewProps {
  queue: TodayQueueResponse | null;
  theme: "light" | "dark";
  focusProductKey?: string | null;
  onClearFocus?: () => void;
  onToggleTheme: () => void;
  onDecide: (input: DecisionInput) => Promise<void>;
  onUndo: () => Promise<void>;
  onLoadSample: () => Promise<void>;
  onJumpToPools: () => void;
  onJumpToResearch: (productKey?: string) => void;
  onJumpToHistory?: () => void;
  onJumpToMarket?: () => void;
}

type ViewMode = "card" | "list";
type ListSort = "rank" | "score" | "ceiling" | "sales" | "price";

export const ExploreQueueView: React.FC<ExploreQueueViewProps> = ({
  queue,
  theme,
  focusProductKey,
  onClearFocus,
  onToggleTheme,
  onDecide,
  onUndo,
  onLoadSample,
  onJumpToPools,
  onJumpToResearch,
  onJumpToHistory,
  onJumpToMarket,
}) => {
  const undecidedItems = queue?.items ?? [];
  const allItems =
    queue?.all_items && queue.all_items.length > 0
      ? queue.all_items
      : undecidedItems;

  const [viewMode, setViewMode] = useState<ViewMode>("card");
  const [showAllInCardMode, setShowAllInCardMode] = useState(false);
  const [cardIdx, setCardIdx] = useState(0);
  const [imgIdx, setImgIdx] = useState(0);
  const [drawerItem, setDrawerItem] = useState<ExploreCardItem | null>(null);
  const [passOpen, setPassOpen] = useState(false);
  const [showOtherInput, setShowOtherInput] = useState(false);
  const [otherNote, setOtherNote] = useState("");
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [failedImgs, setFailedImgs] = useState<Record<string, boolean>>({});
  const [tierFilter, setTierFilter] = useState<string>("all");
  const [listSort, setListSort] = useState<ListSort>("rank");
  const [exporting, setExporting] = useState(false);
  const toastTimerRef = useRef<number | null>(null);

  const deck = showAllInCardMode ? allItems : undecidedItems;
  const safeIdx = deck.length > 0 ? Math.min(cardIdx, deck.length - 1) : 0;
  const current = deck[safeIdx] ?? null;

  // Handle cross-page deep link (e.g. from Market Dashboard direction button)
  useEffect(() => {
    if (!focusProductKey) return;
    const inUndecided = undecidedItems.findIndex(
      (x) => x.product_key === focusProductKey
    );
    if (inUndecided >= 0) {
      setShowAllInCardMode(false);
      setViewMode("card");
      setCardIdx(inUndecided);
    } else {
      const inAll = allItems.findIndex((x) => x.product_key === focusProductKey);
      if (inAll >= 0) {
        setShowAllInCardMode(true);
        setViewMode("card");
        setCardIdx(inAll);
      }
    }
    onClearFocus?.();
  }, [focusProductKey, undecidedItems, allItems, onClearFocus]);

  useEffect(() => {
    setImgIdx(0);
    setPassOpen(false);
    setShowOtherInput(false);
    setOtherNote("");
  }, [current?.product_key]);

  // Preload next card's first image
  useEffect(() => {
    const next = deck[safeIdx + 1];
    if (!next) return;
    const src = resolveImageSrc(next.cached_images[0], next.image_urls[0]);
    if (src) {
      const img = new Image();
      img.src = src;
    }
  }, [deck, safeIdx]);

  const showToast = useCallback((msg: string) => {
    setToastMsg(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToastMsg(null), 5000);
  }, []);

  const handleAction = useCallback(
    async (
      action: DecisionInput["action"],
      reasonCode?: string,
      reasonNote?: string,
      toastLabel?: string,
      targetItem?: ExploreCardItem
    ) => {
      const target = targetItem ?? current;
      if (!target || submitting) return;
      setSubmitting(true);
      try {
        await onDecide({
          product_key: target.product_key,
          action,
          reason_code: reasonCode ?? null,
          reason_note: reasonNote ?? null,
        });
        setPassOpen(false);
        setShowOtherInput(false);
        setOtherNote("");
        const shortName = (target.title_zh || target.title_ru).slice(0, 14);
        showToast(`已${toastLabel ?? action}：${shortName}`);
      } finally {
        setSubmitting(false);
      }
    },
    [current, onDecide, showToast, submitting]
  );

  const handleUndo = useCallback(async () => {
    await onUndo();
    setToastMsg(null);
  }, [onUndo]);

  const handleOtherSubmit = useCallback(async () => {
    const trimmed = otherNote.trim();
    if (!trimmed) return;
    await handleAction(
      "pass",
      "other",
      trimmed,
      `标记不感兴趣（${trimmed.slice(0, 8)}）`
    );
  }, [handleAction, otherNote]);

  // Keyboard shortcuts for card mode
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (document.activeElement?.tagName || "").toUpperCase();
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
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
        setDrawerItem(null);
        setPassOpen(false);
        setShowOtherInput(false);
        return;
      }

      if (viewMode !== "card" || !current) return;

      if (passOpen && !showOtherInput) {
        const num = Number(e.key);
        if (num >= 1 && num <= 7) {
          e.preventDefault();
          const reason = PASS_REASONS[num - 1];
          void handleAction(
            "pass",
            reason.code,
            undefined,
            `不感兴趣（${reason.label}）`
          );
          return;
        }
      }

      const key = e.key.toLowerCase();
      if (e.code === "Space" || key === "i") {
        e.preventDefault();
        setDrawerItem((prev) => (prev ? null : current));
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
        e.preventDefault();
        setCardIdx((i) => Math.max(0, i - 1));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        setCardIdx((i) => Math.min(deck.length - 1, i + 1));
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    viewMode,
    current,
    deck.length,
    handleAction,
    handleUndo,
    passOpen,
    showOtherInput,
  ]);

  const sortedListItems = useMemo(() => {
    const base =
      tierFilter === "all"
        ? [...allItems]
        : allItems.filter((x) => x.tier === tierFilter);
    if (listSort === "score") {
      base.sort((a, b) => b.total_score - a.total_score);
    } else if (listSort === "ceiling") {
      base.sort(
        (a, b) =>
          (b.purchase_ceiling_cny ?? -999) - (a.purchase_ceiling_cny ?? -999)
      );
    } else if (listSort === "sales") {
      base.sort((a, b) => (b.sales_30d ?? 0) - (a.sales_30d ?? 0));
    } else if (listSort === "price") {
      base.sort((a, b) => (a.price_rub ?? 999999) - (b.price_rub ?? 999999));
    }
    return base;
  }, [allItems, tierFilter, listSort]);

  const decidedCount = allItems.filter((x) => !!x.current_decision).length;
  const progressPct =
    allItems.length > 0 ? Math.round((decidedCount / allItems.length) * 100) : 0;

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

  const handleCopyCandidateList = async () => {
    const selected = allItems.filter(
      (x) =>
        x.current_decision === "candidate" ||
        x.current_decision === "research" ||
        x.current_decision === "watch"
    );
    const lines = selected.map((p) => {
      const tag = DECISION_LABELS[p.current_decision || ""] || "关注";
      const ceil =
        p.purchase_ceiling_cny != null
          ? `¥${p.purchase_ceiling_cny.toFixed(1)}`
          : "—";
      return `[${tag}] ${p.title_zh || p.title_ru}｜${TIER_LABELS[p.tier] || p.tier} ${p.total_score.toFixed(1)}分｜售价 ${p.price_rub ? Math.round(p.price_rub) + "₽" : "—"}｜30天月销 ${p.sales_30d ?? "—"}｜采购上限 ${ceil}｜${p.ozon_url || ""}`;
    });
    const text =
      lines.length > 0
        ? `Ozon 选品清单（${queue?.run_date || "最新"}）：\n` + lines.join("\n")
        : "当前尚未勾选候选或观察商品。";
    await navigator.clipboard.writeText(text);
    showToast(`已复制 ${lines.length} 个商品清单，可直接粘贴到微信/飞书发给采购`);
  };

  const handleExportHtml = async () => {
    if (!queue?.run_date || exporting) return;
    setExporting(true);
    try {
      const res = await api.exportRunHtmlReport(queue.run_date);
      showToast(`已导出网页版日报「${res.file_name}」到下载目录`);
      await api.openLocalPath(res.file_path);
    } catch (e) {
      showToast(`导出失败：${String(e)}`);
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="relative flex-1 flex flex-col px-7 pt-4 pb-4 overflow-hidden">
      {/* Top Bar */}
      <header
        className="flex items-center justify-between gap-3 mb-3 shrink-0 flex-wrap"
        data-tauri-drag-region
      >
        <div className="flex items-center gap-3 flex-wrap">
          {/* Dual Mode Switcher */}
          <div
            className="inline-flex p-0.5 rounded-[10px] gap-0.5"
            style={{ background: "var(--pill-bg)" }}
          >
            <button
              type="button"
              onClick={() => setViewMode("card")}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-[8px] text-[12px] font-medium border-0 cursor-pointer"
              style={{
                background:
                  viewMode === "card" ? "var(--pill-active)" : "transparent",
                color:
                  viewMode === "card"
                    ? "var(--text-primary)"
                    : "var(--text-secondary)",
              }}
            >
              <LayoutGrid size={13} />
              <span>极速筛卡</span>
            </button>
            <button
              type="button"
              onClick={() => setViewMode("list")}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-[8px] text-[12px] font-medium border-0 cursor-pointer"
              style={{
                background:
                  viewMode === "list" ? "var(--pill-active)" : "transparent",
                color:
                  viewMode === "list"
                    ? "var(--text-primary)"
                    : "var(--text-secondary)",
              }}
            >
              <List size={13} />
              <span>全览清单 ({allItems.length})</span>
            </button>
          </div>

          {viewMode === "card" && allItems.length > 0 && (
            <div className="flex items-center gap-2">
              <span
                className="num text-[12px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {deck.length > 0
                  ? `第 ${safeIdx + 1} / ${deck.length} 张`
                  : `已处理 ${decidedCount} / ${allItems.length}`}
              </span>
              <div
                className="w-24 h-1.5 rounded-full overflow-hidden"
                style={{ background: "var(--bar-track)" }}
              >
                <div
                  className="h-full rounded-full transition-all duration-300"
                  style={{
                    width: `${progressPct}%`,
                    background: "var(--accent-blue)",
                  }}
                />
              </div>
              <button
                type="button"
                onClick={() => {
                  setShowAllInCardMode((v) => !v);
                  setCardIdx(0);
                }}
                className="px-2.5 py-1 rounded-full text-[11.5px] border-0 cursor-pointer"
                style={{
                  background: "var(--pill-bg)",
                  color: "var(--text-secondary)",
                }}
              >
                {showAllInCardMode
                  ? `全部 ${allItems.length} 品`
                  : `仅未处理 (${undecidedItems.length})`}
              </button>
            </div>
          )}
        </div>

        <div className="flex items-center gap-2">
          {queue?.insight && (
            <button
              type="button"
              onClick={onJumpToMarket}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer"
              style={{
                background: "rgba(59, 130, 246, 0.12)",
                border: "1px solid rgba(59, 130, 246, 0.25)",
                color: "var(--accent-blue)",
              }}
            >
              <TrendingUp size={13} />
              <span>市场大盘</span>
            </button>
          )}

          {queue?.funnel && (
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
                  <Filter size={13} strokeWidth={1.5} />
                  <span>筛选过程</span>
                </button>
              </Dialog.Trigger>
              <Dialog.Portal>
                <Dialog.Overlay className="fixed inset-0 bg-black/20 backdrop-blur-[2px] z-40" />
                <Dialog.Content className="glass-sheet fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[580px] max-w-[92vw] max-h-[84vh] overflow-y-auto rounded-2xl p-6 z-50">
                  <div className="flex items-center justify-between mb-4">
                    <Dialog.Title className="text-[15.5px] font-semibold">
                      本轮筛选漏斗、时间判断与已否决热门品
                    </Dialog.Title>
                    <Dialog.Close className="p-1 rounded-full cursor-pointer border-0 bg-transparent">
                      <X size={16} />
                    </Dialog.Close>
                  </div>

                  <div className="grid grid-cols-3 gap-2.5 mb-4">
                    {[
                      ["命中类目", queue.funnel.categories],
                      ["初筛跨境新品", queue.funnel.products],
                      ["逐条排查", queue.funnel.reviewed],
                      ["保留候选", queue.funnel.candidates],
                      ["核查核心词", queue.funnel.keywords_checked],
                      ["最终入选", queue.funnel.selected],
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
                        <div className="num text-[18px] font-bold mt-0.5">
                          {v ?? "—"}
                        </div>
                      </div>
                    ))}
                  </div>

                  {queue.notes.length > 0 && (
                    <div className="mb-4">
                      <div
                        className="text-[12px] font-semibold mb-1.5"
                        style={{ color: "var(--text-muted)" }}
                      >
                        本轮筛选备注与时间窗口判断
                      </div>
                      <ul
                        className="rounded-xl p-3 text-[12px] leading-relaxed flex flex-col gap-1.5 list-disc pl-6"
                        style={{ background: "var(--pill-bg)" }}
                      >
                        {queue.notes.map((n, i) => (
                          <li key={i}>{n}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {queue.rejected_hot.length > 0 && (
                    <div className="mb-4">
                      <div
                        className="text-[12px] font-semibold mb-2"
                        style={{ color: "var(--text-muted)" }}
                      >
                        已否决的高风险热门品（为什么没推）
                      </div>
                      <div className="flex flex-col gap-2">
                        {queue.rejected_hot.map((r, i) => (
                          <div
                            key={i}
                            className="rounded-xl p-3 text-[12px]"
                            style={{
                              background: "var(--pill-bg)",
                              borderLeft: "3px solid var(--accent-red)",
                            }}
                          >
                            <div className="font-semibold">{r.category}</div>
                            <div
                              className="text-[11.5px] mt-0.5"
                              style={{ color: "var(--text-muted)" }}
                            >
                              {r.evidence}
                            </div>
                            <div className="mt-0.5">{r.reason}</div>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  <div
                    className="rounded-xl p-3 text-[11.5px] leading-relaxed"
                    style={{
                      background: "var(--pill-bg)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    <strong>评分规则：</strong>
                    需求规模 15% + 增长趋势 15% + 竞争空间 20% + 先例验证 20% +
                    售后风险 15% + 时间窗口 10% + 物流合规 5%（满分 5 分）。
                  </div>
                </Dialog.Content>
              </Dialog.Portal>
            </Dialog.Root>
          )}

          {queue?.run_date && (
            <button
              type="button"
              onClick={() => void handleExportHtml()}
              disabled={exporting}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] cursor-pointer"
              style={{
                background: "var(--pill-bg)",
                border: "1px solid var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              <Download size={13} />
              <span>{exporting ? "导出中..." : "导出网页版"}</span>
            </button>
          )}

          <button
            type="button"
            onClick={onToggleTheme}
            title={theme === "light" ? "切换深色模式" : "切换浅色模式"}
            className="p-2 rounded-full cursor-pointer"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {theme === "light" ? <Moon size={14} /> : <Sun size={14} />}
          </button>
        </div>
      </header>

      {/* Main Workspace */}
      {allItems.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center text-center max-w-[440px] mx-auto">
          <Sparkles
            size={34}
            strokeWidth={1.3}
            className="mb-3"
            style={{ color: "var(--accent-blue)" }}
          />
          <h2 className="text-[18px] font-semibold mb-1.5">等待今日选品推荐</h2>
          <p
            className="text-[13px] mb-5 leading-relaxed"
            style={{ color: "var(--text-secondary)" }}
          >
            每天早上 07:30 自动选品任务会为您筛出当日 Ozon 跨境标杆新品；也可以先载入演示样本体验操作流程。
          </p>
          <button
            type="button"
            onClick={() => void onLoadSample()}
            className="px-5 py-2.5 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
            style={{ background: "var(--accent-blue)" }}
          >
            载入演示样本体验
          </button>
        </div>
      ) : viewMode === "list" ? (
        /* ==================== MODE B: FULL 30-PRODUCT LIST TABLE ==================== */
        <div className="flex-1 flex flex-col overflow-hidden">
          <div className="flex items-center justify-between gap-3 mb-3 shrink-0 flex-wrap">
            <div className="flex items-center gap-1.5 flex-wrap">
              {[
                ["all", `全部 (${allItems.length})`],
                ["main", `主推 (${allItems.filter((x) => x.tier === "main").length})`],
                ["early", `提前布局 (${allItems.filter((x) => x.tier === "early").length})`],
                ["secondary", `次推 (${allItems.filter((x) => x.tier === "secondary").length})`],
                ["watch", `观察 (${allItems.filter((x) => x.tier === "watch").length})`],
              ].map(([id, lbl]) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setTierFilter(id)}
                  className="px-3 py-1 rounded-full text-[12px] font-medium border-0 cursor-pointer"
                  style={{
                    background:
                      tierFilter === id ? "var(--accent-blue)" : "var(--pill-bg)",
                    color: tierFilter === id ? "#fff" : "var(--text-secondary)",
                  }}
                >
                  {lbl}
                </button>
              ))}
            </div>

            <div className="flex items-center gap-2">
              <span className="text-[12px]" style={{ color: "var(--text-muted)" }}>
                排序：
              </span>
              <select
                value={listSort}
                onChange={(e) => setListSort(e.target.value as ListSort)}
                className="rounded-lg px-2.5 py-1 text-[12px]"
                style={{
                  background: "var(--pill-bg)",
                  border: "1px solid var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                <option value="rank">默认推荐顺序</option>
                <option value="score">综合评分高 → 低</option>
                <option value="ceiling">采购上限高 → 低</option>
                <option value="sales">30天销量高 → 低</option>
                <option value="price">售价低 → 高</option>
              </select>
              <button
                type="button"
                onClick={() => void handleCopyCandidateList()}
                className="inline-flex items-center gap-1 px-3 py-1 rounded-lg text-[12px] cursor-pointer"
                style={{
                  background: "var(--pill-bg)",
                  border: "1px solid var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                <Copy size={12} />
                <span>复制候选清单</span>
              </button>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto glass-l2 rounded-2xl">
            <table className="w-full text-[12.5px] border-collapse">
              <thead className="sticky top-0 z-10" style={{ background: "var(--card-bg)" }}>
                <tr
                  style={{
                    color: "var(--text-muted)",
                    borderBottom: "1px solid var(--border-subtle)",
                  }}
                >
                  <th className="text-left py-2.5 px-3 font-medium">商品</th>
                  <th className="text-left py-2.5 px-2 font-medium">档位 / 评分</th>
                  <th className="text-right py-2.5 px-2 font-medium">售价</th>
                  <th className="text-right py-2.5 px-2 font-medium">30天销量</th>
                  <th className="text-right py-2.5 px-2 font-medium">退货率</th>
                  <th className="text-right py-2.5 px-2 font-medium">采购上限</th>
                  <th className="text-left py-2.5 px-2 font-medium">决策状态</th>
                  <th className="text-right py-2.5 px-3 font-medium">快速操作</th>
                </tr>
              </thead>
              <tbody>
                {sortedListItems.map((it) => {
                  const thumb = resolveImageSrc(
                    it.cached_images[0],
                    it.image_urls[0]
                  );
                  const ret = it.core_keyword?.return_rate_pct;
                  return (
                    <tr
                      key={it.product_key}
                      onClick={() => setDrawerItem(it)}
                      className="cursor-pointer transition-colors hover:bg-black/5"
                      style={{ borderBottom: "1px solid var(--border-subtle)" }}
                    >
                      <td className="py-2.5 px-3">
                        <div className="flex items-center gap-2.5 max-w-[300px]">
                          {thumb ? (
                            <img
                              src={thumb}
                              alt=""
                              className="w-10 h-10 rounded-lg object-cover shrink-0 bg-white"
                            />
                          ) : (
                            <div
                              className="w-10 h-10 rounded-lg shrink-0 flex items-center justify-center"
                              style={{ background: "var(--pill-bg)" }}
                            >
                              <ImageOff size={14} style={{ color: "var(--text-muted)" }} />
                            </div>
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
                        {it.price_rub != null ? `${Math.round(it.price_rub)} ₽` : "—"}
                      </td>
                      <td className="num text-right py-2.5 px-2 whitespace-nowrap font-medium">
                        {it.sales_30d != null ? it.sales_30d.toLocaleString() : "—"}
                        {it.sales_growth_pct != null && (
                          <span
                            className="text-[10.5px] ml-1"
                            style={{ color: "var(--accent-emerald)" }}
                          >
                            +{Math.round(it.sales_growth_pct)}%
                          </span>
                        )}
                      </td>
                      <td className="num text-right py-2.5 px-2 whitespace-nowrap">
                        {ret != null ? `${ret.toFixed(1)}%` : "—"}
                      </td>
                      <td
                        className="num text-right py-2.5 px-2 whitespace-nowrap font-bold"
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
                              待决策
                            </span>
                          )}
                          {it.has_research_report && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                onJumpToResearch(it.product_key);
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
                              void handleAction(
                                "research",
                                undefined,
                                undefined,
                                "加入深度调研",
                                it
                              )
                            }
                            className="px-2 py-1 rounded-lg text-[11px] font-medium border-0 cursor-pointer"
                            style={{
                              background: "rgba(59, 130, 246, 0.12)",
                              color: "var(--accent-blue)",
                            }}
                          >
                            深调
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void handleAction(
                                "candidate",
                                undefined,
                                undefined,
                                "加入候选池",
                                it
                              )
                            }
                            className="px-2 py-1 rounded-lg text-[11px] font-medium border-0 cursor-pointer"
                            style={{
                              background: "rgba(16, 185, 129, 0.12)",
                              color: "var(--accent-emerald)",
                            }}
                          >
                            候选
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void handleAction(
                                "watch",
                                undefined,
                                undefined,
                                "加入观察池",
                                it
                              )
                            }
                            className="px-2 py-1 rounded-lg text-[11px] border-0 cursor-pointer"
                            style={{
                              background: "var(--pill-bg)",
                              color: "var(--text-secondary)",
                            }}
                          >
                            观察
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
      ) : !current ? (
        /* ==================== QUEUE COMPLETED SUMMARY PAGE ==================== */
        <div className="flex-1 overflow-y-auto py-4">
          <div className="max-w-[960px] mx-auto">
            <div className="glass-l2 rounded-2xl p-6 mb-4">
              <h2 className="text-[20px] font-bold mb-1">
                本轮今日选品已全部决策完成（共 {allItems.length} 品）
              </h2>
              <p
                className="text-[13px] mb-4"
                style={{ color: "var(--text-secondary)" }}
              >
                下方汇总了您本轮加入候选/深度调研、加入观察与已跳过的全部商品，可一键复制清单发微信/飞书，或直接导出网页版日报。
              </p>
              <div className="flex items-center gap-2.5 flex-wrap">
                <button
                  type="button"
                  onClick={() => void handleCopyCandidateList()}
                  className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
                  style={{ background: "var(--accent-emerald)" }}
                >
                  <Copy size={14} />
                  <span>一键复制候选清单（发采购微信/飞书）</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleExportHtml()}
                  className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
                  style={{ background: "var(--accent-blue)" }}
                >
                  <Download size={14} />
                  <span>导出离线网页版日报</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setShowAllInCardMode(true);
                    setCardIdx(0);
                  }}
                  className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-[12.5px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  <RotateCcw size={13} />
                  <span>回看全部 {allItems.length} 张卡片</span>
                </button>
                <button
                  type="button"
                  onClick={onJumpToPools}
                  className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-[12.5px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  <Sparkles size={13} />
                  <span>前往选品池</span>
                </button>
                <button
                  type="button"
                  onClick={onJumpToHistory}
                  className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-[12.5px] cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  <Archive size={13} />
                  <span>查看历史报告</span>
                </button>
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-3.5">
              {(
                [
                  [
                    "候选 / 深度调研",
                    allItems.filter(
                      (x) =>
                        x.current_decision === "candidate" ||
                        x.current_decision === "research"
                    ),
                    "var(--accent-emerald)",
                  ],
                  [
                    "观察池",
                    allItems.filter((x) => x.current_decision === "watch"),
                    "var(--accent-amber)",
                  ],
                  [
                    "已淘汰 / 跳过",
                    allItems.filter((x) => x.current_decision === "pass"),
                    "var(--text-muted)",
                  ],
                ] as const
              ).map(([title, list, color]) => (
                <div key={title} className="glass-l2 rounded-2xl p-4">
                  <div
                    className="text-[13.5px] font-bold mb-2.5"
                    style={{ color }}
                  >
                    {title}（{list.length}）
                  </div>
                  {list.length === 0 ? (
                    <div
                      className="text-[12px]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      暂无商品
                    </div>
                  ) : (
                    <div className="flex flex-col gap-1.5">
                      {list.map((p) => (
                        <button
                          key={p.product_key}
                          type="button"
                          onClick={() => setDrawerItem(p)}
                          className="text-left rounded-xl px-3 py-2 text-[12px] border-0 cursor-pointer"
                          style={{
                            background: "var(--pill-bg)",
                            color: "var(--text-primary)",
                          }}
                        >
                          <div className="font-medium truncate">
                            {p.title_zh || p.title_ru}
                          </div>
                          <div
                            className="num text-[11px]"
                            style={{ color: "var(--text-muted)" }}
                          >
                            {p.price_rub ? `${Math.round(p.price_rub)} ₽` : "—"} ·
                            上限{" "}
                            {p.purchase_ceiling_cny != null
                              ? `¥${p.purchase_ceiling_cny.toFixed(1)}`
                              : "—"}
                          </div>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </div>
          </div>
        </div>
      ) : (
        /* ==================== MODE A: ENHANCED QUICK CARD MODE ==================== */
        <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
          <div className="flex-1 flex items-center justify-center min-h-0 overflow-hidden">
            <div className="glass-l2 w-full max-w-[1060px] h-full max-h-[540px] rounded-3xl overflow-hidden grid grid-cols-1 lg:grid-cols-12">
              {/* Left 5 cols: Product Image Carousel */}
              <div
                className="lg:col-span-5 relative flex items-center justify-center overflow-hidden min-h-[240px]"
                style={{ background: "var(--pill-bg)" }}
              >
                {!imgBroken && activeImgSrc ? (
                  <img
                    src={activeImgSrc}
                    alt={current.title_zh || current.title_ru}
                    onError={() =>
                      setFailedImgs((prev) => ({ ...prev, [activeImgSrc]: true }))
                    }
                    className="w-full h-full object-contain p-4"
                  />
                ) : (
                  <div className="flex flex-col items-center gap-2 text-[12px]" style={{ color: "var(--text-muted)" }}>
                    <ImageOff size={28} strokeWidth={1.3} />
                    <span>商品主图暂未加载，可点右上角直达 Ozon 查看</span>
                  </div>
                )}

                {/* Tier & Watchlist Badges */}
                <div className="absolute top-3 left-3 flex items-center gap-1.5 flex-wrap">
                  <span
                    className="px-2.5 py-1 rounded-full text-[11.5px] font-bold text-white"
                    style={{
                      background:
                        current.tier === "main"
                          ? "var(--accent-emerald)"
                          : current.tier === "early"
                            ? "var(--accent-blue)"
                            : current.tier === "secondary"
                              ? "var(--accent-amber)"
                              : "#64748b",
                    }}
                  >
                    {TIER_LABELS[current.tier] || current.tier} ·{" "}
                    {current.total_score.toFixed(2)} 分
                  </span>
                  {current.is_watchlisted && (
                    <span
                      className="px-2.5 py-1 rounded-full text-[11px] font-semibold"
                      style={{
                        background: "rgba(245, 158, 11, 0.9)",
                        color: "#fff",
                      }}
                    >
                      已持续观察 {current.watch_days ?? 0} 天
                    </span>
                  )}
                  {current.has_research_report && (
                    <button
                      type="button"
                      onClick={() => onJumpToResearch(current.product_key)}
                      className="px-2.5 py-1 rounded-full text-[11px] font-semibold border-0 cursor-pointer"
                      style={{
                        background: "rgba(16, 185, 129, 0.92)",
                        color: "#fff",
                      }}
                    >
                      深调：{current.latest_verdict_label} ↗
                    </button>
                  )}
                </div>

                {/* Prev / Next Image Arrows */}
                {mediaUrls.length > 1 && (
                  <>
                    <button
                      type="button"
                      onClick={() =>
                        setImgIdx(
                          (i) => (i - 1 + mediaUrls.length) % mediaUrls.length
                        )
                      }
                      className="absolute left-2.5 top-1/2 -translate-y-1/2 p-1.5 rounded-full border-0 cursor-pointer"
                      style={{ background: "rgba(0,0,0,0.45)", color: "#fff" }}
                    >
                      <ChevronLeft size={16} />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        setImgIdx((i) => (i + 1) % mediaUrls.length)
                      }
                      className="absolute right-2.5 top-1/2 -translate-y-1/2 p-1.5 rounded-full border-0 cursor-pointer"
                      style={{ background: "rgba(0,0,0,0.45)", color: "#fff" }}
                    >
                      <ChevronRight size={16} />
                    </button>
                  </>
                )}
              </div>

              {/* Right 7 cols: Full Decision Info */}
              <div className="lg:col-span-7 p-6 flex flex-col justify-between overflow-y-auto">
                <div>
                  {/* Title & Ozon Link */}
                  <div className="flex items-start justify-between gap-2 mb-1.5">
                    <h2 className="text-[19px] font-bold leading-snug">
                      {current.title_zh || current.title_ru}
                    </h2>
                    <button
                      type="button"
                      onClick={() =>
                        void openExternalUrl(
                          current.ozon_url ||
                            `https://www.ozon.ru/product/${current.sku}/`
                        )
                      }
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] shrink-0 cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      <span>Ozon 原页</span>
                      <ExternalLink size={11} />
                    </button>
                  </div>
                  <div
                    className="text-[12px] truncate mb-2.5"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {current.title_ru}
                  </div>

                  {/* Selling & Warning Tag Pills */}
                  {((current.tags && current.tags.length > 0) ||
                    (current.warn_tags && current.warn_tags.length > 0)) && (
                    <div className="flex flex-wrap gap-1.5 mb-3">
                      {(current.tags || []).map((t, i) => (
                        <span
                          key={`tg-${i}`}
                          className="text-[11px] font-medium px-2 py-0.5 rounded-md"
                          style={{
                            background: "rgba(59, 130, 246, 0.12)",
                            color: "var(--accent-blue)",
                          }}
                        >
                          {t}
                        </span>
                      ))}
                      {(current.warn_tags || []).map((t, i) => (
                        <span
                          key={`wt-${i}`}
                          className="text-[11px] font-medium px-2 py-0.5 rounded-md"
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

                  {/* 3 Big Core KPIs */}
                  <div className="grid grid-cols-3 gap-2.5 mb-3.5">
                    <div
                      className="rounded-xl px-3.5 py-2.5"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <div
                        className="text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        当前售价
                      </div>
                      <div className="num text-[19px] font-bold">
                        {current.price_rub != null
                          ? `${Math.round(current.price_rub).toLocaleString()} ₽`
                          : "—"}
                      </div>
                      <div
                        className="num text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {current.price_cny != null
                          ? `约 ¥${current.price_cny}`
                          : "—"}
                      </div>
                    </div>
                    <div
                      className="rounded-xl px-3.5 py-2.5"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <div
                        className="text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        近 30 天销量
                      </div>
                      <div className="num text-[19px] font-bold">
                        {current.sales_30d != null
                          ? current.sales_30d.toLocaleString()
                          : "—"}
                      </div>
                      <div
                        className="num text-[11px] flex items-center gap-1"
                        style={{ color: "var(--accent-emerald)" }}
                      >
                        {current.sales_growth_pct != null && (
                          <span>+{Math.round(current.sales_growth_pct)}%</span>
                        )}
                        <span style={{ color: "var(--text-muted)" }}>
                          · <Star size={10} className="inline" />{" "}
                          {current.rating ?? "—"} ({current.reviews ?? 0})
                        </span>
                      </div>
                    </div>
                    <div
                      className="rounded-xl px-3.5 py-2.5"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <div
                        className="text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        初算采购上限
                      </div>
                      <div
                        className="num text-[19px] font-bold"
                        style={{
                          color:
                            (current.purchase_ceiling_cny ?? 0) > 0
                              ? "var(--accent-emerald)"
                              : "var(--accent-red)",
                        }}
                      >
                        {current.purchase_ceiling_cny != null
                          ? `¥${current.purchase_ceiling_cny.toFixed(1)}`
                          : "—"}
                      </div>
                      <div
                        className="num text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {current.weight_g != null
                          ? `${current.weight_g} g · ${current.est?.logistics_group || ""}`
                          : "—"}
                      </div>
                    </div>
                  </div>

                  {/* Top 2-3 Numbered Reasons */}
                  <div className="mb-3">
                    <div className="flex items-center justify-between mb-1.5">
                      <span
                        className="text-[11.5px] font-semibold"
                        style={{ color: "var(--text-muted)" }}
                      >
                        推荐理由
                      </span>
                      <button
                        type="button"
                        onClick={() => setDrawerItem(current)}
                        className="inline-flex items-center gap-1 text-[11.5px] font-medium bg-transparent border-0 p-0 cursor-pointer"
                        style={{ color: "var(--accent-blue)" }}
                      >
                        <Info size={12} />
                        <span>查看先例、长尾词与完整详情 (Space)</span>
                      </button>
                    </div>
                    <ul className="flex flex-col gap-1 text-[12.5px] leading-relaxed">
                      {current.reasons.slice(0, 3).map((r, i) => (
                        <li key={i} className="flex items-start gap-1.5">
                          <span
                            className="num text-[11px] font-bold mt-0.5 shrink-0"
                            style={{ color: "var(--accent-emerald)" }}
                          >
                            {i + 1}.
                          </span>
                          <span>{r}</span>
                        </li>
                      ))}
                    </ul>
                  </div>

                  {/* Core Keyword Mini-Strip */}
                  {current.core_keyword && (
                    <div
                      className="rounded-xl px-3 py-2 text-[11.5px] flex items-center justify-between gap-2 flex-wrap"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <span>
                        核心词：<strong>{current.core_keyword.ru}</strong>
                        {current.core_keyword.zh
                          ? `（${current.core_keyword.zh}）`
                          : ""}
                      </span>
                      <span className="num flex items-center gap-2.5" style={{ color: "var(--text-secondary)" }}>
                        {current.core_keyword.monthly_searches != null && (
                          <span>
                            月搜 {current.core_keyword.monthly_searches.toLocaleString()}
                          </span>
                        )}
                        {current.core_keyword.search_growth_pct != null && (
                          <span
                            style={{
                              color:
                                current.core_keyword.search_growth_pct >= 0
                                  ? "var(--accent-emerald)"
                                  : "var(--accent-red)",
                            }}
                          >
                            {current.core_keyword.search_growth_pct > 0 ? "+" : ""}
                            {current.core_keyword.search_growth_pct.toFixed(1)}%
                          </span>
                        )}
                        {current.core_keyword.return_rate_pct != null && (
                          <span>
                            退货 {current.core_keyword.return_rate_pct.toFixed(1)}%
                          </span>
                        )}
                      </span>
                    </div>
                  )}
                </div>

                {/* Action Dock */}
                <div className="pt-3 mt-3 relative" style={{ borderTop: "1px solid var(--border-subtle)" }}>
                  {passOpen && (
                    <div
                      className="glass-sheet absolute bottom-14 left-0 w-[340px] rounded-2xl p-3.5 z-30"
                      style={{ border: "1px solid var(--border-subtle)" }}
                    >
                      <div className="text-[12px] font-semibold mb-2">
                        选择淘汰理由（按 1–7 快捷键直选）
                      </div>
                      <div className="flex flex-wrap gap-1.5 mb-2">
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
                                  `淘汰（${r.label}）`
                                );
                              }
                            }}
                            className="px-2.5 py-1 rounded-lg text-[11.5px] border-0 cursor-pointer"
                            style={{
                              background: "var(--pill-bg)",
                              color: "var(--text-primary)",
                            }}
                          >
                            {i < 7 ? `${i + 1}. ` : ""}
                            {r.label}
                          </button>
                        ))}
                      </div>
                      {showOtherInput && (
                        <div className="flex gap-1.5 mt-2">
                          <input
                            type="text"
                            value={otherNote}
                            onChange={(e) => setOtherNote(e.target.value)}
                            placeholder="请填写具体原因..."
                            autoFocus
                            onKeyDown={(e) => {
                              if (e.key === "Enter") void handleOtherSubmit();
                            }}
                            className="flex-1 rounded-lg px-2.5 py-1 text-[12px]"
                            style={{
                              background: "var(--pill-bg)",
                              border: "1px solid var(--border-subtle)",
                              color: "var(--text-primary)",
                            }}
                          />
                          <button
                            type="button"
                            disabled={!otherNote.trim()}
                            onClick={() => void handleOtherSubmit()}
                            className="px-3 py-1 rounded-lg text-[12px] font-semibold text-white border-0 cursor-pointer disabled:opacity-40"
                            style={{ background: "var(--accent-red)" }}
                          >
                            提交
                          </button>
                        </div>
                      )}
                    </div>
                  )}

                  <div className="flex items-center gap-2 flex-wrap">
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() => setPassOpen((v) => !v)}
                      className="px-3.5 py-2 rounded-xl text-[12.5px] font-medium border-0 cursor-pointer"
                      style={{
                        background: "rgba(239, 68, 68, 0.12)",
                        color: "var(--accent-red)",
                      }}
                    >
                      不感兴趣 <span className="kbd ml-1">1</span>
                    </button>
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() =>
                        void handleAction("watch", undefined, undefined, "加入观察池")
                      }
                      className="inline-flex items-center gap-1 px-3.5 py-2 rounded-xl text-[12.5px] font-medium border-0 cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        color: "var(--text-primary)",
                      }}
                    >
                      <Eye size={13} />
                      <span>观察</span>
                      <span className="kbd ml-0.5">2</span>
                    </button>
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() =>
                        void handleAction(
                          "research",
                          undefined,
                          undefined,
                          "加入深度调研队列"
                        )
                      }
                      className="inline-flex items-center gap-1 px-3.5 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-blue)" }}
                    >
                      <Microscope size={13} />
                      <span>深度调研</span>
                      <span className="kbd ml-0.5">3</span>
                    </button>
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() =>
                        void handleAction(
                          "candidate",
                          undefined,
                          undefined,
                          "加入候选池"
                        )
                      }
                      className="inline-flex items-center gap-1 px-3.5 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-emerald)" }}
                    >
                      <Sparkles size={13} />
                      <span>加入候选</span>
                      <span className="kbd ml-0.5">4</span>
                    </button>

                    <div className="ml-auto flex items-center gap-1">
                      <button
                        type="button"
                        disabled={safeIdx <= 0}
                        onClick={() => setCardIdx((i) => Math.max(0, i - 1))}
                        className="p-2 rounded-lg border-0 cursor-pointer disabled:opacity-35"
                        style={{
                          background: "var(--pill-bg)",
                          color: "var(--text-primary)",
                        }}
                        title="上一张 (←)"
                      >
                        <ChevronLeft size={15} />
                      </button>
                      <button
                        type="button"
                        disabled={safeIdx >= deck.length - 1}
                        onClick={() =>
                          setCardIdx((i) => Math.min(deck.length - 1, i + 1))
                        }
                        className="p-2 rounded-lg border-0 cursor-pointer disabled:opacity-35"
                        style={{
                          background: "var(--pill-bg)",
                          color: "var(--text-primary)",
                        }}
                        title="下一张 (→)"
                      >
                        <ChevronRight size={15} />
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>

          {/* Bottom Clickable Thumbnail Quick-Jump Strip */}
          <div className="mt-3 shrink-0">
            <div className="flex items-center gap-2 overflow-x-auto pb-1">
              {deck.map((it, i) => {
                const active = i === safeIdx;
                const thumb = resolveImageSrc(
                  it.cached_images[0],
                  it.image_urls[0]
                );
                return (
                  <button
                    key={it.product_key}
                    type="button"
                    onClick={() => setCardIdx(i)}
                    className="shrink-0 flex items-center gap-2 px-2 py-1.5 rounded-xl cursor-pointer transition-all text-left w-[156px]"
                    style={{
                      background: active ? "var(--card-bg)" : "var(--pill-bg)",
                      border: active
                        ? "1.5px solid var(--accent-blue)"
                        : "1px solid transparent",
                      opacity: active ? 1 : 0.78,
                    }}
                  >
                    {thumb ? (
                      <img
                        src={thumb}
                        alt=""
                        className="w-8 h-8 rounded-md object-cover shrink-0 bg-white"
                      />
                    ) : (
                      <div
                        className="w-8 h-8 rounded-md shrink-0"
                        style={{ background: "var(--bar-track)" }}
                      />
                    )}
                    <div className="min-w-0">
                      <div className="text-[11px] font-semibold truncate">
                        {i + 1}. {it.title_zh || it.title_ru}
                      </div>
                      <div
                        className="num text-[10px] truncate"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {it.price_rub ? `${Math.round(it.price_rub)}₽` : "—"} ·{" "}
                        {TIER_LABELS[it.tier] || it.tier}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* Undo Toast */}
      {toastMsg && (
        <div
          className="glass-sheet fixed bottom-6 left-1/2 -translate-x-1/2 px-4 py-2.5 rounded-full flex items-center gap-3 text-[12.5px] z-40 shadow-lg"
          style={{ border: "1px solid var(--border-subtle)" }}
        >
          <AlertCircle size={14} style={{ color: "var(--accent-blue)" }} />
          <span>{toastMsg}</span>
          <button
            type="button"
            onClick={() => void handleUndo()}
            className="inline-flex items-center gap-1 font-semibold bg-transparent border-0 p-0 cursor-pointer"
            style={{ color: "var(--accent-blue)" }}
          >
            <RotateCcw size={12} />
            <span>撤销</span>
          </button>
        </div>
      )}

      {/* Reusable 480px Full Product Detail Drawer */}
      <ProductDetailDrawer
        item={drawerItem}
        open={!!drawerItem}
        onClose={() => setDrawerItem(null)}
        onQuickAction={async (pk, act) => {
          const itemObj = allItems.find((x) => x.product_key === pk);
          await handleAction(
            act,
            undefined,
            undefined,
            act === "research"
              ? "加入深度调研"
              : act === "candidate"
                ? "加入候选池"
                : "加入观察池",
            itemObj
          );
          setDrawerItem(null);
        }}
        onJumpToReport={(pk) => {
          setDrawerItem(null);
          onJumpToResearch(pk);
        }}
      />
    </div>
  );
};
