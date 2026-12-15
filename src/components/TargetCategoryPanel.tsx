import React, { useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Filter, Minus, Plus, Search, Trash2, X } from "lucide-react";
import ozonCategoryTreeData from "../data/ozon-categories.json";
import type { TargetCategoryRule } from "../types/api";

export interface OzonCategoryChild {
  id: string;
  name_zh: string;
  name_en: string;
  name_ru: string;
}

export interface OzonCategoryRoot extends OzonCategoryChild {
  children: OzonCategoryChild[];
}

export const OZON_CATEGORY_TREE: OzonCategoryRoot[] =
  ozonCategoryTreeData as OzonCategoryRoot[];

const MAX_CATEGORIES = 30;
const MIN_QUOTA = 1;
const MAX_QUOTA = 50;
const MAX_TOTAL_QUOTA = 100;
const DEFAULT_QUOTA = 5;

interface TargetCategoryPanelProps {
  enabled: boolean;
  categories: TargetCategoryRule[];
  defaultRecCount: number;
  saving: boolean;
  dirty: boolean;
  onChange: (next: {
    category_scope_enabled: boolean;
    target_categories: TargetCategoryRule[];
  }) => void;
  onSave: () => Promise<void>;
}

export const TargetCategoryPanel: React.FC<TargetCategoryPanelProps> = ({
  enabled,
  categories,
  defaultRecCount,
  saving,
  dirty,
  onChange,
  onSave,
}) => {
  const [expanded, setExpanded] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [expandedRoots, setExpandedRoots] = useState<Record<string, boolean>>({});
  const [limitHint, setLimitHint] = useState<string | null>(null);

  const selectedIds = useMemo(() => new Set(categories.map((c) => c.id)), [categories]);
  const totalQuota = useMemo(
    () => categories.reduce((sum, c) => sum + Math.max(MIN_QUOTA, c.quota || MIN_QUOTA), 0),
    [categories]
  );

  const filteredTree = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return OZON_CATEGORY_TREE;
    return OZON_CATEGORY_TREE.reduce<OzonCategoryRoot[]>((acc, root) => {
      const rootMatches =
        root.name_zh.toLowerCase().includes(q) ||
        root.name_en.toLowerCase().includes(q) ||
        root.name_ru.toLowerCase().includes(q);
      const matchingChildren = root.children.filter(
        (child) =>
          child.name_zh.toLowerCase().includes(q) ||
          child.name_en.toLowerCase().includes(q) ||
          child.name_ru.toLowerCase().includes(q)
      );
      if (rootMatches) {
        acc.push(root);
      } else if (matchingChildren.length > 0) {
        acc.push({ ...root, children: matchingChildren });
      }
      return acc;
    }, []);
  }, [searchQuery]);

  const emit = (nextEnabled: boolean, nextCategories: TargetCategoryRule[]) => {
    setLimitHint(null);
    onChange({
      category_scope_enabled: nextEnabled,
      target_categories: nextCategories,
    });
  };

  const toggleRootCategory = (root: OzonCategoryRoot) => {
    if (selectedIds.has(root.id)) {
      emit(
        enabled,
        categories.filter((c) => c.id !== root.id)
      );
      return;
    }

    // Selecting L1 supersedes any already-selected L2 children under this root
    const childPrefix = `${root.id}/`;
    const withoutChildren = categories.filter((c) => !c.id.startsWith(childPrefix));
    if (withoutChildren.length >= MAX_CATEGORIES) {
      setLimitHint(`最多支持同时限定 ${MAX_CATEGORIES} 个类目。`);
      return;
    }
    const baseTotal = withoutChildren.reduce((s, c) => s + c.quota, 0);
    const remaining = MAX_TOTAL_QUOTA - baseTotal;
    if (remaining <= 0) {
      setLimitHint(`单日合计配额已达上限 ${MAX_TOTAL_QUOTA} 款，请先调低已有类目数量。`);
      return;
    }
    const nextRule: TargetCategoryRule = {
      id: root.id,
      name_zh: root.name_zh,
      path_zh: root.name_zh,
      name_en: root.name_en,
      name_ru: root.name_ru,
      quota: Math.min(DEFAULT_QUOTA, remaining),
    };
    emit(enabled, [...withoutChildren, nextRule]);
  };

  const toggleChildCategory = (root: OzonCategoryRoot, child: OzonCategoryChild) => {
    if (selectedIds.has(child.id)) {
      emit(
        enabled,
        categories.filter((c) => c.id !== child.id)
      );
      return;
    }

    // Selecting L2 supersedes its L1 parent if L1 was checked
    const withoutParent = categories.filter((c) => c.id !== root.id);
    if (withoutParent.length >= MAX_CATEGORIES) {
      setLimitHint(`最多支持同时限定 ${MAX_CATEGORIES} 个类目。`);
      return;
    }
    const baseTotal = withoutParent.reduce((s, c) => s + c.quota, 0);
    const remaining = MAX_TOTAL_QUOTA - baseTotal;
    if (remaining <= 0) {
      setLimitHint(`单日合计配额已达上限 ${MAX_TOTAL_QUOTA} 款，请先调低已有类目数量。`);
      return;
    }
    const nextRule: TargetCategoryRule = {
      id: child.id,
      name_zh: child.name_zh,
      path_zh: `${root.name_zh} / ${child.name_zh}`,
      name_en: child.name_en,
      name_ru: child.name_ru || root.name_ru,
      quota: Math.min(DEFAULT_QUOTA, remaining),
    };
    emit(enabled, [...withoutParent, nextRule]);
  };

  const updateQuota = (id: string, rawNext: number) => {
    const othersTotal = categories
      .filter((c) => c.id !== id)
      .reduce((s, c) => s + c.quota, 0);
    const maxAllowed = Math.min(MAX_QUOTA, Math.max(MIN_QUOTA, MAX_TOTAL_QUOTA - othersTotal));
    const safeVal = Number.isFinite(rawNext)
      ? Math.max(MIN_QUOTA, Math.min(maxAllowed, Math.round(rawNext)))
      : MIN_QUOTA;
    if (rawNext > maxAllowed) {
      setLimitHint(`受单类目上限 ${MAX_QUOTA} 款及合计上限 ${MAX_TOTAL_QUOTA} 款限制，已自动调整为 ${safeVal} 款。`);
    } else {
      setLimitHint(null);
    }
    onChange({
      category_scope_enabled: enabled,
      target_categories: categories.map((c) => (c.id === id ? { ...c, quota: safeVal } : c)),
    });
  };

  const activeScope = enabled && categories.length > 0;
  const searching = searchQuery.trim().length > 0;

  return (
    <div className="glass-l2 rounded-2xl overflow-hidden">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
        className="w-full px-5 py-3.5 flex items-center justify-between gap-3 text-left bg-transparent border-0 cursor-pointer"
      >
        <div className="flex items-center gap-2 min-w-0">
          <Filter size={15} style={{ color: "var(--accent-blue)" }} className="shrink-0" />
          <span className="text-[13.5px] font-semibold">高级选品模式 · 限定 Ozon 类目</span>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <span
            className="text-[11.5px] font-medium px-2.5 py-0.5 rounded-full"
            style={
              activeScope
                ? { background: "rgba(16, 185, 129, 0.14)", color: "#059669" }
                : { background: "var(--pill-bg)", color: "var(--text-secondary)" }
            }
          >
            {activeScope
              ? `已限定 ${categories.length} 个类目 · 目标共 ${totalQuota} 款`
              : `未开启 · 全类目自动选品（默认每日 ${defaultRecCount} 款）`}
          </span>
          <ChevronDown
            size={15}
            style={{
              color: "var(--text-secondary)",
              transform: expanded ? "rotate(180deg)" : "rotate(0deg)",
              transition: "transform 150ms ease",
            }}
          />
        </div>
      </button>

      {expanded && (
        <div
          className="px-5 pb-5 pt-4 flex flex-col gap-4"
          style={{ borderTop: "1px solid var(--border-subtle)" }}
        >
          {/* Enable Switch */}
          <label className="flex items-start justify-between gap-3 cursor-pointer">
            <div className="flex flex-col gap-0.5">
              <span className="text-[13px] font-semibold">启用限定类目选品（白名单）</span>
              <span className="text-[12px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                开启后仅在下方勾选的 Ozon 官方类目中选品，当日目标为各类目配额之和（上限 {MAX_TOTAL_QUOTA} 款）；候选不足时有多少选多少，不跨类凑数。关闭时保留已选清单。
              </span>
            </div>
            <input
              type="checkbox"
              aria-label="启用限定类目选品"
              checked={enabled}
              onChange={(e) => emit(e.target.checked, categories)}
              className="mt-1 shrink-0"
            />
          </label>

          {/* Ozon Official Chinese Category Tree Picker */}
          <div
            className="flex flex-col gap-2.5 transition-opacity"
            style={{ opacity: enabled ? 1 : 0.6 }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12.5px] font-semibold" style={{ color: "var(--text-secondary)" }}>
                Ozon 官方中文类目树（点击勾选一级或二级类目）
              </span>
              <span className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
                共 {OZON_CATEGORY_TREE.length} 个一级类目
              </span>
            </div>

            <div className="relative flex items-center">
              <Search
                size={14}
                className="absolute left-3 pointer-events-none"
                style={{ color: "var(--text-muted)" }}
              />
              <input
                type="text"
                aria-label="搜索 Ozon 类目"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="搜索 Ozon 中文类目（如：家用照明、汽车电子、宠物、炊具）..."
                className="opaque-input w-full rounded-xl pl-8 pr-8 py-2 text-[12.5px]"
              />
              {searchQuery && (
                <button
                  type="button"
                  aria-label="清除搜索"
                  onClick={() => setSearchQuery("")}
                  className="absolute right-2.5 p-0.5 bg-transparent border-0 cursor-pointer"
                  style={{ color: "var(--text-muted)" }}
                >
                  <X size={13} />
                </button>
              )}
            </div>

            <div
              className="rounded-xl overflow-y-auto p-2 flex flex-col gap-1"
              style={{
                maxHeight: 240,
                background: "var(--pill-bg)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              {filteredTree.length === 0 ? (
                <div className="py-6 text-center text-[12px]" style={{ color: "var(--text-muted)" }}>
                  未找到匹配的 Ozon 类目，请尝试更换中文关键词。
                </div>
              ) : (
                filteredTree.map((root) => {
                  const isRootExpanded = searching || Boolean(expandedRoots[root.id]);
                  const rootChecked = selectedIds.has(root.id);
                  const selectedChildCount = root.children.filter((ch) =>
                    selectedIds.has(ch.id)
                  ).length;

                  return (
                    <div key={root.id} className="flex flex-col">
                      <div className="flex items-center gap-1.5 px-1.5 py-1 rounded-lg hover:bg-black/5 dark:hover:bg-white/5">
                        <button
                          type="button"
                          aria-label={`展开或收起 ${root.name_zh}`}
                          onClick={() =>
                            setExpandedRoots((prev) => ({
                              ...prev,
                              [root.id]: !prev[root.id],
                            }))
                          }
                          className="p-0.5 bg-transparent border-0 cursor-pointer shrink-0 flex items-center"
                          style={{ color: "var(--text-muted)" }}
                        >
                          {isRootExpanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                        </button>
                        <label className="flex-1 flex items-center justify-between gap-2 text-[12.5px] cursor-pointer select-none">
                          <span className="flex items-center gap-2">
                            <input
                              type="checkbox"
                              aria-label={`选择一级类目 ${root.name_zh}`}
                              checked={rootChecked}
                              onChange={() => toggleRootCategory(root)}
                            />
                            <span className="font-medium">{root.name_zh}</span>
                          </span>
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            {rootChecked
                              ? "已选全部子类"
                              : selectedChildCount > 0
                                ? `已选 ${selectedChildCount} 个子类`
                                : `${root.children.length} 个子类`}
                          </span>
                        </label>
                      </div>

                      {isRootExpanded && (
                        <div className="pl-7 pr-2 py-1 flex flex-wrap gap-1.5">
                          {root.children.map((child) => {
                            const childChecked = selectedIds.has(child.id);
                            return (
                              <button
                                key={child.id}
                                type="button"
                                aria-pressed={childChecked}
                                onClick={() => toggleChildCategory(root, child)}
                                className="px-2.5 py-1 rounded-lg text-[11.5px] cursor-pointer transition-colors"
                                style={
                                  childChecked
                                    ? {
                                        background: "var(--accent-blue)",
                                        color: "#fff",
                                        border: "1px solid transparent",
                                      }
                                    : rootChecked
                                      ? {
                                          background: "rgba(16, 185, 129, 0.12)",
                                          color: "var(--text-primary)",
                                          border: "1px solid rgba(16, 185, 129, 0.25)",
                                        }
                                      : {
                                          background: "var(--surface-solid, transparent)",
                                          color: "var(--text-secondary)",
                                          border: "1px solid var(--border-subtle)",
                                        }
                                }
                              >
                                {child.name_zh}
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          </div>

          {limitHint && (
            <div
              className="rounded-xl px-3 py-2 text-[12px]"
              style={{
                background: "rgba(245, 158, 11, 0.12)",
                border: "1px solid rgba(245, 158, 11, 0.28)",
                color: "var(--text-primary)",
              }}
            >
              {limitHint}
            </div>
          )}

          {/* Selected Categories & Per-Category Quotas */}
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12.5px] font-semibold" style={{ color: "var(--text-secondary)" }}>
                已选类目与单日数量配额（{categories.length} / {MAX_CATEGORIES}）
              </span>
              <div className="flex items-center gap-3">
                <span className="text-[12px] font-medium num" style={{ color: "var(--text-primary)" }}>
                  合计 {totalQuota} / {MAX_TOTAL_QUOTA} 款
                </span>
                {categories.length > 0 && (
                  <button
                    type="button"
                    onClick={() => emit(enabled, [])}
                    className="inline-flex items-center gap-1 text-[11.5px] bg-transparent border-0 cursor-pointer"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <Trash2 size={12} />
                    <span>清空已选</span>
                  </button>
                )}
              </div>
            </div>

            {categories.length === 0 ? (
              <div
                className="rounded-xl px-4 py-3 text-[12px]"
                style={{
                  background: "var(--pill-bg)",
                  color: "var(--text-muted)",
                  border: "1px dashed var(--border-subtle)",
                }}
              >
                暂未勾选任何类目。请从上方 Ozon 官方中文类目树中点选需要限定的类目（未勾选时按默认全类目选品）。
              </div>
            ) : (
              <div className="flex flex-col gap-2">
                {categories.map((rule) => {
                  const isL1 = !rule.id.includes("/");
                  return (
                    <div
                      key={rule.id}
                      className="rounded-xl px-3.5 py-2 flex items-center justify-between gap-3"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                      }}
                    >
                      <div className="flex items-center gap-2 min-w-0">
                        <span className="text-[12.5px] font-medium truncate">{rule.path_zh}</span>
                        {isL1 && (
                          <span
                            className="text-[10.5px] px-1.5 py-0.5 rounded-md shrink-0"
                            style={{
                              background: "rgba(59, 130, 246, 0.14)",
                              color: "var(--accent-blue)",
                            }}
                          >
                            全部子类
                          </span>
                        )}
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0">
                        <button
                          type="button"
                          aria-label={`减少 ${rule.path_zh} 数量`}
                          onClick={() => updateQuota(rule.id, rule.quota - 1)}
                          disabled={rule.quota <= MIN_QUOTA}
                          className="w-6 h-6 rounded-lg flex items-center justify-center cursor-pointer disabled:opacity-40"
                          style={{
                            background: "transparent",
                            border: "1px solid var(--border-subtle)",
                            color: "var(--text-primary)",
                          }}
                        >
                          <Minus size={12} />
                        </button>
                        <input
                          type="number"
                          aria-label={`${rule.path_zh} 选品数量`}
                          min={MIN_QUOTA}
                          max={MAX_QUOTA}
                          value={rule.quota}
                          onChange={(e) => updateQuota(rule.id, Number(e.target.value))}
                          className="opaque-input w-14 rounded-lg px-2 py-1 text-center text-[12.5px] num"
                        />
                        <button
                          type="button"
                          aria-label={`增加 ${rule.path_zh} 数量`}
                          onClick={() => updateQuota(rule.id, rule.quota + 1)}
                          disabled={rule.quota >= MAX_QUOTA || totalQuota >= MAX_TOTAL_QUOTA}
                          className="w-6 h-6 rounded-lg flex items-center justify-center cursor-pointer disabled:opacity-40"
                          style={{
                            background: "transparent",
                            border: "1px solid var(--border-subtle)",
                            color: "var(--text-primary)",
                          }}
                        >
                          <Plus size={12} />
                        </button>
                        <span className="text-[11.5px] mr-1" style={{ color: "var(--text-muted)" }}>
                          款
                        </span>
                        <button
                          type="button"
                          aria-label={`移除 ${rule.path_zh}`}
                          onClick={() =>
                            emit(
                              enabled,
                              categories.filter((c) => c.id !== rule.id)
                            )
                          }
                          className="p-1 bg-transparent border-0 cursor-pointer"
                          style={{ color: "var(--text-muted)" }}
                        >
                          <X size={14} />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* Save Bar */}
          <div className="flex items-center justify-between gap-3 pt-1 flex-wrap">
            <button
              type="button"
              disabled={saving || !dirty}
              onClick={() => void onSave()}
              className="px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer disabled:opacity-50"
              style={{ background: "var(--accent-blue)" }}
            >
              {saving ? "保存中..." : "保存类目配置"}
            </button>
            <span className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              保存后下次自动选品立即生效，无需重启 Antigravity。
            </span>
          </div>
        </div>
      )}
    </div>
  );
};
