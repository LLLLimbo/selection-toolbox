import { useState } from "react";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { TargetCategoryPanel } from "../components/TargetCategoryPanel";
import type { TargetCategoryRule } from "../types/api";

function Harness({
  initialEnabled = false,
  initialCategories = [],
  onSave = vi.fn().mockResolvedValue(undefined),
}: {
  initialEnabled?: boolean;
  initialCategories?: TargetCategoryRule[];
  onSave?: (state: {
    category_scope_enabled: boolean;
    target_categories: TargetCategoryRule[];
  }) => Promise<void>;
}) {
  const [enabled, setEnabled] = useState(initialEnabled);
  const [categories, setCategories] = useState<TargetCategoryRule[]>(initialCategories);
  const dirty =
    enabled !== initialEnabled ||
    JSON.stringify(categories) !== JSON.stringify(initialCategories);

  return (
    <TargetCategoryPanel
      enabled={enabled}
      categories={categories}
      defaultRecCount={30}
      saving={false}
      dirty={dirty}
      onChange={(next) => {
        setEnabled(next.category_scope_enabled);
        setCategories(next.target_categories);
      }}
      onSave={() => onSave({ category_scope_enabled: enabled, target_categories: categories })}
    />
  );
}

describe("TargetCategoryPanel", () => {
  it("starts collapsed by default and expands to allow searching, selecting L1/L2 mutually exclusively, and setting quotas", async () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    render(<Harness onSave={onSave} />);

    const headerBtn = screen.getByRole("button", { name: /高级选品模式/ });
    expect(headerBtn).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText(/全类目自动选品（默认每日 30 款）/)).toBeInTheDocument();

    fireEvent.click(headerBtn);
    expect(headerBtn).toHaveAttribute("aria-expanded", "true");

    // Enable whitelist mode
    fireEvent.click(screen.getByLabelText("启用限定类目选品"));

    // Search for a level-2 category ("家用照明") and select it
    const searchInput = screen.getByLabelText("搜索 Ozon 类目");
    fireEvent.change(searchInput, { target: { value: "家用照明" } });
    fireEvent.click(screen.getByRole("button", { name: "家用照明" }));

    expect(screen.getByText("建筑和装修 / 家用照明")).toBeInTheDocument();
    expect(screen.getByText("合计 5 / 100 款")).toBeInTheDocument();

    // Selecting the parent L1 ("建筑和装修") supersedes its L2 child ("家用照明")
    fireEvent.click(screen.getByLabelText("选择一级类目 建筑和装修"));
    expect(screen.queryByText("建筑和装修 / 家用照明")).not.toBeInTheDocument();
    expect(screen.getByText("全部子类")).toBeInTheDocument();

    // Selecting L2 ("家用照明") again supersedes L1
    fireEvent.click(screen.getByRole("button", { name: "家用照明" }));
    expect(screen.getByText("建筑和装修 / 家用照明")).toBeInTheDocument();

    // Search for a second category ("汽车电子产品") and adjust per-category quotas
    fireEvent.change(searchInput, { target: { value: "汽车电子产品" } });
    fireEvent.click(screen.getByRole("button", { name: "汽车电子产品" }));

    fireEvent.change(screen.getByLabelText("建筑和装修 / 家用照明 选品数量"), {
      target: { value: "3" },
    });
    fireEvent.change(screen.getByLabelText("汽车用品 / 汽车电子产品 选品数量"), {
      target: { value: "2" },
    });

    expect(screen.getByText("合计 5 / 100 款")).toBeInTheDocument();
    expect(screen.getByText("已限定 2 个类目 · 目标共 5 款")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "保存类目配置" }));
    await waitFor(() => {
      expect(onSave).toHaveBeenCalledWith({
        category_scope_enabled: true,
        target_categories: [
          expect.objectContaining({
            id: "construction-and-renovation/household-lighting",
            name_zh: "家用照明",
            name_en: "Household Lighting",
            quota: 3,
          }),
          expect.objectContaining({
            id: "car-products/car-electronics",
            name_zh: "汽车电子产品",
            name_en: "Car Electronics",
            quota: 2,
          }),
        ],
      });
    });
  });
});
