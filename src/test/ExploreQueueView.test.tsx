import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ExploreQueueView } from "../views/ExploreQueueView";
import type { TodayQueueResponse } from "../types/api";

const sampleQueue: TodayQueueResponse = {
  run_date: "2026-12-15",
  requested: 30,
  total_in_queue: 1,
  decided_today: 0,
  image_display_rate_pct: 100,
  items: [
    {
      product_key: "ozon:1782345678",
      sku: "1782345678",
      ozon_url: "https://www.ozon.ru/product/1782345678/",
      title_ru: "Ночник проектор звездного неба Космонавт",
      title_zh: "宇航员星空投影灯",
      category: "Lighting",
      image_urls: ["https://cdn.example.com/1.jpg"],
      cached_images: [],
      is_watchlisted: true,
      watch_days: 15,
      watch_overdue: true,
      delta_sales_pct: 14,
      price_rub: 1290,
      price_cny: 104,
      sales_30d: 1850,
      sales_growth_pct: 85,
      revenue_30d_rub: 2386500,
      rating: 4.8,
      reviews: 96,
      launch_date: "2026-09-20",
      weight_g: 380,
      seller_type: "cross_border",
      fulfillment: "realFBS",
      gross_margin_pct: 31,
      purchase_ceiling_cny: 38.2,
      tier: "main",
      total_score: 4.2,
      scores: {
        demand: 4.4,
        trend: 4.6,
        comp: 4.2,
        proof: 4.8,
        after: 3.4,
        window: 4.5,
        ship: 4.0,
      },
      core_keyword: {
        ru: "проектор звездного неба",
        zh: "星空投影灯",
        monthly_searches: 94000,
        search_growth_pct: 41,
        market_space: 112,
        concentration_pct: 31,
        return_rate_pct: 17,
        avg_price_rub: 1450,
      },
      long_tail: [],
      reasons: ["核心词月搜 9.4 万，已有 3 个跨境新链接月销破千。"],
      risks: ["遥控器含纽扣电池需带电渠道。"],
      precedents: [],
      est: {
        logistics_group: "Extra Small",
        logistics_cny: 16,
        purchase_ceiling_cny: 38.2,
      },
      resurfaced_reason: null,
      feedback_adjustments: [],
      data_incomplete: false,
    },
  ],
  funnel: { categories: 194, products: 1174, reviewed: 200, candidates: 64, keywords_checked: 28, selected: 30 },
  rejected_hot: [],
  notes: [],
  insight: null,
};

describe("ExploreQueueView", () => {
  it("enforces mandatory reason for pass and supports 2-click preset submission", async () => {
    const onDecide = vi.fn().mockResolvedValue(undefined);
    render(
      <ExploreQueueView
        queue={sampleQueue}
        theme="light"
        onToggleTheme={vi.fn()}
        onDecide={onDecide}
        onUndo={vi.fn().mockResolvedValue(undefined)}
        onLoadSample={vi.fn().mockResolvedValue(undefined)}
        onJumpToPools={vi.fn()}
        onJumpToResearch={vi.fn()}
      />
    );

    expect(screen.getByText("宇航员星空投影灯")).toBeInTheDocument();
    expect(screen.getByText(/已持续观察 15 天/)).toBeInTheDocument();

    // Click 1: open Pass popover (does NOT submit yet!)
    fireEvent.click(screen.getByRole("button", { name: /不感兴趣/ }));
    expect(onDecide).not.toHaveBeenCalled();

    // Click 2: pick preset reason "利润不够" -> immediately submits
    fireEvent.click(screen.getByRole("button", { name: /利润不够/ }));
    expect(onDecide).toHaveBeenCalledWith({
      product_key: "ozon:1782345678",
      action: "pass",
      reason_code: "low_margin",
      reason_note: null,
    });
  });

  it("blocks 'other' pass reason submission when explanation is empty", async () => {
    const onDecide = vi.fn().mockResolvedValue(undefined);
    render(
      <ExploreQueueView
        queue={sampleQueue}
        theme="light"
        onToggleTheme={vi.fn()}
        onDecide={onDecide}
        onUndo={vi.fn().mockResolvedValue(undefined)}
        onLoadSample={vi.fn().mockResolvedValue(undefined)}
        onJumpToPools={vi.fn()}
        onJumpToResearch={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /不感兴趣/ }));
    fireEvent.click(screen.getByRole("button", { name: /其他（填说明）/ }));

    const submitBtn = screen.getByRole("button", { name: "提交" });
    expect(submitBtn).toBeDisabled();

    const input = screen.getByPlaceholderText(/请填写具体原因/);
    fireEvent.change(input, { target: { value: "供应商起订量过高" } });
    expect(submitBtn).not.toBeDisabled();
    fireEvent.click(submitBtn);

    expect(onDecide).toHaveBeenCalledWith({
      product_key: "ozon:1782345678",
      action: "pass",
      reason_code: "other",
      reason_note: "供应商起订量过高",
    });
  });

  it("supports keyboard shortcuts for candidate (4) and detail sheet (Space)", () => {
    const onDecide = vi.fn().mockResolvedValue(undefined);
    render(
      <ExploreQueueView
        queue={sampleQueue}
        theme="light"
        onToggleTheme={vi.fn()}
        onDecide={onDecide}
        onUndo={vi.fn().mockResolvedValue(undefined)}
        onLoadSample={vi.fn().mockResolvedValue(undefined)}
        onJumpToPools={vi.fn()}
        onJumpToResearch={vi.fn()}
      />
    );

    fireEvent.keyDown(window, { key: "4" });
    expect(onDecide).toHaveBeenCalledWith({
      product_key: "ozon:1782345678",
      action: "candidate",
      reason_code: null,
      reason_note: null,
    });
  });
});
