import React, { useMemo, useState } from "react";
import { Download, FolderOpen, FileText, Sun, Moon } from "lucide-react";
import { MarketInsightPanel } from "../components/MarketInsightPanel";
import type {
  ExploreCardItem,
  HtmlExportResult,
  InsightHistoryEntry,
} from "../types/api";
import { api } from "../lib/tauri";

interface MarketDashboardViewProps {
  insights: InsightHistoryEntry[];
  fallbackInsight?: Record<string, any> | null;
  fallbackRunDate?: string | null;
  products: ExploreCardItem[];
  theme: "light" | "dark";
  onToggleTheme: () => void;
  onJumpToProduct: (productKey: string) => void;
  onJumpToQueue: () => void;
}

export const MarketDashboardView: React.FC<MarketDashboardViewProps> = ({
  insights,
  fallbackInsight,
  fallbackRunDate,
  products,
  theme,
  onToggleTheme,
  onJumpToProduct,
  onJumpToQueue,
}) => {
  const [selectedDate, setSelectedDate] = useState<string>(
    insights[0]?.run_date || fallbackRunDate || ""
  );
  const [exporting, setExporting] = useState(false);
  const [exportRes, setExportRes] = useState<HtmlExportResult | null>(null);
  const [exportErr, setExportErr] = useState<string | null>(null);

  const activeEntry = useMemo(() => {
    if (insights.length === 0) return null;
    return insights.find((e) => e.run_date === selectedDate) ?? insights[0];
  }, [insights, selectedDate]);

  const effectiveInsight = activeEntry?.insight ?? fallbackInsight ?? null;
  const effectiveDate = activeEntry?.run_date ?? fallbackRunDate ?? null;

  const handleExport = async () => {
    if (!effectiveDate || exporting) return;
    setExporting(true);
    setExportErr(null);
    try {
      const res = await api.exportRunHtmlReport(effectiveDate);
      setExportRes(res);
    } catch (e) {
      setExportErr(String(e));
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="flex-1 flex flex-col overflow-hidden">
      {/* Top Bar */}
      <header
        className="px-7 py-4 flex items-center justify-between gap-3 shrink-0"
        style={{ borderBottom: "1px solid var(--border-subtle)" }}
        data-tauri-drag-region
      >
        <div>
          <h1 className="text-[17px] font-bold">市场大盘洞察</h1>
          <p className="text-[12px]" style={{ color: "var(--text-muted)" }}>
            每周一更新俄语区核心大盘数据、高增类目、4 个月消费日历与税费汇率预警
          </p>
        </div>

        <div className="flex items-center gap-2">
          {insights.length > 0 && (
            <select
              value={activeEntry?.run_date || ""}
              onChange={(e) => {
                setSelectedDate(e.target.value);
                setExportRes(null);
              }}
              className="rounded-xl px-3 py-1.5 text-[12.5px] font-medium cursor-pointer"
              style={{
                background: "var(--pill-bg)",
                border: "1px solid var(--border-subtle)",
                color: "var(--text-primary)",
              }}
              aria-label="切换市场大盘期数"
            >
              {insights.map((e) => (
                <option key={e.run_date} value={e.run_date}>
                  {e.run_date} 期
                </option>
              ))}
            </select>
          )}

          {effectiveDate && (
            <button
              type="button"
              onClick={() => void handleExport()}
              disabled={exporting}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[12.5px] font-medium cursor-pointer"
              style={{
                background: "var(--pill-bg)",
                border: "1px solid var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            >
              <Download size={13} />
              <span>{exporting ? "导出中..." : "导出网页版报告"}</span>
            </button>
          )}

          <button
            type="button"
            onClick={onToggleTheme}
            title={theme === "light" ? "切换深色模式" : "切换浅色模式"}
            className="p-2 rounded-xl cursor-pointer"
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

      {/* Export Result Banner */}
      {(exportRes || exportErr) && (
        <div
          className="mx-7 mt-3 px-4 py-2.5 rounded-xl flex items-center justify-between gap-3 text-[12.5px] shrink-0"
          style={{
            background: exportErr
              ? "rgba(239, 68, 68, 0.12)"
              : "rgba(16, 185, 129, 0.12)",
            border: exportErr
              ? "1px solid rgba(239, 68, 68, 0.28)"
              : "1px solid rgba(16, 185, 129, 0.28)",
          }}
        >
          <span>
            {exportErr
              ? `导出失败：${exportErr}`
              : `已导出离线网页版报告「${exportRes!.file_name}」（含 ${exportRes!.item_count} 品与 ${exportRes!.report_count} 份深度报告），可直接发微信/飞书群双击打开`}
          </span>
          {exportRes && (
            <div className="flex items-center gap-2 shrink-0">
              <button
                type="button"
                onClick={() => void api.openLocalPath(exportRes.file_path)}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] font-semibold text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-emerald)" }}
              >
                <FileText size={12} />
                <span>浏览器打开</span>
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
          )}
        </div>
      )}

      {/* Main Scrollable Canvas */}
      <div className="flex-1 overflow-y-auto px-7 py-5">
        <div className="max-w-[1160px] mx-auto">
          <MarketInsightPanel
            insight={effectiveInsight}
            runDate={effectiveDate}
            products={products}
            onJumpToProduct={onJumpToProduct}
            onJumpToQueue={onJumpToQueue}
          />
        </div>
      </div>
    </div>
  );
};
