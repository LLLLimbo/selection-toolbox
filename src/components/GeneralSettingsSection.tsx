import React from "react";
import type { AppSettings } from "../types/api";
import { TargetCategoryPanel } from "./TargetCategoryPanel";

const INSIGHT_CYCLE_PRESETS = [
  { days: 1, label: "每天" },
  { days: 3, label: "每 3 天" },
  { days: 7, label: "每周（默认）" },
  { days: 14, label: "每两周" },
  { days: 30, label: "每月" },
];

interface GeneralSettingsSectionProps {
  draft: AppSettings;
  saving: boolean;
  categoryScopeDirty: boolean;
  onChangeDraft: (next: AppSettings) => void;
  onSave: () => Promise<void>;
}

export const GeneralSettingsSection: React.FC<GeneralSettingsSectionProps> = ({
  draft,
  saving,
  categoryScopeDirty,
  onChangeDraft,
  onSave,
}) => {
  return (
    <div className="max-w-[640px] mx-auto flex flex-col gap-5">
      <h2 className="text-[18px] font-semibold">常规与推荐参数</h2>
      <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
        <div className="grid grid-cols-2 gap-4">
          <label className="flex flex-col gap-1.5 text-[12.5px]">
            <span style={{ color: "var(--text-secondary)" }}>每日推荐条数 N（5–100）</span>
            <input
              type="number"
              min={5}
              max={100}
              value={draft.rec_count}
              onChange={(e) => onChangeDraft({ ...draft, rec_count: Number(e.target.value) })}
              className="opaque-input rounded-xl px-3 py-2 num"
            />
          </label>

          <label className="flex flex-col gap-1.5 text-[12.5px]">
            <span style={{ color: "var(--text-secondary)" }}>不感兴趣去重窗口（天）</span>
            <input
              type="number"
              min={1}
              max={365}
              value={draft.pass_cooldown_days}
              onChange={(e) =>
                onChangeDraft({ ...draft, pass_cooldown_days: Number(e.target.value) })
              }
              className="opaque-input rounded-xl px-3 py-2 num"
            />
          </label>

          <label className="flex flex-col gap-1.5 text-[12.5px]">
            <span style={{ color: "var(--text-secondary)" }}>数据显著变化复苏阈值（%）</span>
            <input
              type="number"
              min={10}
              max={500}
              value={draft.resurface_sales_growth_pct}
              onChange={(e) =>
                onChangeDraft({
                  ...draft,
                  resurface_sales_growth_pct: Number(e.target.value),
                })
              }
              className="opaque-input rounded-xl px-3 py-2 num"
            />
          </label>

          <label className="flex flex-col gap-1.5 text-[12.5px]">
            <span style={{ color: "var(--text-secondary)" }}>观察池超时提醒（天）</span>
            <input
              type="number"
              min={1}
              max={90}
              value={draft.watch_remind_days}
              onChange={(e) =>
                onChangeDraft({ ...draft, watch_remind_days: Number(e.target.value) })
              }
              className="opaque-input rounded-xl px-3 py-2 num"
            />
          </label>

          <div className="col-span-2 flex flex-col gap-2 text-[12.5px]">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span style={{ color: "var(--text-secondary)" }}>
                市场大盘分析报告周期（天，1–90）
              </span>
              <div className="flex items-center gap-1.5 flex-wrap">
                {INSIGHT_CYCLE_PRESETS.map((preset) => {
                  const active = draft.insight_interval_days === preset.days;
                  return (
                    <button
                      key={preset.days}
                      type="button"
                      onClick={() =>
                        onChangeDraft({ ...draft, insight_interval_days: preset.days })
                      }
                      className="px-2.5 py-0.5 rounded-full text-[11.5px] cursor-pointer transition-colors"
                      style={
                        active
                          ? {
                              background: "var(--accent-blue)",
                              color: "#fff",
                              border: "1px solid transparent",
                            }
                          : {
                              background: "var(--pill-bg)",
                              color: "var(--text-secondary)",
                              border: "1px solid var(--border-subtle)",
                            }
                      }
                    >
                      {preset.label}
                    </button>
                  );
                })}
              </div>
            </div>
            <input
              type="number"
              aria-label="市场大盘分析报告周期（天）"
              min={1}
              max={90}
              value={draft.insight_interval_days}
              onChange={(e) =>
                onChangeDraft({
                  ...draft,
                  insight_interval_days: Number(e.target.value),
                })
              }
              className="opaque-input rounded-xl px-3 py-2 num"
            />
            <span className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              距离上次生成达到设定天数后，下次自动选品将附带生成最新市场大盘分析报告。
            </span>
          </div>
        </div>

        <div
          className="flex flex-col gap-2.5 pt-3"
          style={{ borderTop: "1px solid var(--border-subtle)" }}
        >
          <label className="flex items-center justify-between text-[13px] cursor-pointer">
            <span>自动选品登录 Seerfar 前弹窗确认（无人值守请保持关闭）</span>
            <input
              type="checkbox"
              checked={draft.confirm_credential_dispatch}
              onChange={(e) =>
                onChangeDraft({ ...draft, confirm_credential_dispatch: e.target.checked })
              }
            />
          </label>
        </div>

        <button
          type="button"
          disabled={saving}
          onClick={() => void onSave()}
          className="self-start px-5 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
          style={{ background: "var(--accent-blue)" }}
        >
          {saving ? "保存中..." : "保存设置"}
        </button>
      </div>

      {/* Advanced Mode: Category-Scoped Selection (Disabled & Collapsed by Default) */}
      <TargetCategoryPanel
        enabled={draft.category_scope_enabled}
        categories={draft.target_categories}
        defaultRecCount={draft.rec_count}
        saving={saving}
        dirty={categoryScopeDirty}
        onChange={(next) => onChangeDraft({ ...draft, ...next })}
        onSave={onSave}
      />
    </div>
  );
};
