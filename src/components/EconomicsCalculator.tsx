import React, { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Calculator, RotateCcw, Sparkles } from "lucide-react";

interface EconomicsCalculatorProps {
  initialPriceRub: number;
  initialWeightG: number;
  initialReturnRatePct: number;
  initialReferenceCostCny?: number | null;
  referenceCostSource?: string | null;
  defaultFx?: number;
  defaultAdsPct?: number;
  defaultPayoutFxPct?: number;
  defaultTargetMarginPct?: number;
  lineScenario?: {
    price_rub?: number;
    weight_g?: number;
    purchase_ceiling_cny?: number;
  } | null;
}

type SpeedMode = "eco" | "std";

const SHIPPING_RATES: Record<
  SpeedMode,
  {
    xs: [number, number];
    bu: [number, number];
    sm: [number, number];
    bg: [number, number];
  }
> = {
  eco: {
    xs: [3.37, 0.0281],
    bu: [25.83, 0.0191],
    sm: [17.97, 0.0281],
    bg: [40.44, 0.0191],
  },
  std: {
    xs: [3.37, 0.0393],
    bu: [25.83, 0.0281],
    sm: [17.97, 0.0393],
    bg: [40.44, 0.0281],
  },
};

export const EconomicsCalculator: React.FC<EconomicsCalculatorProps> = ({
  initialPriceRub,
  initialWeightG,
  initialReturnRatePct,
  initialReferenceCostCny,
  referenceCostSource,
  defaultFx = 12.44,
  defaultAdsPct = 8,
  defaultPayoutFxPct = 2,
  defaultTargetMarginPct = 15,
  lineScenario,
}) => {
  const defaultPackedWeight = Math.round(
    initialWeightG + Math.max(initialWeightG * 0.1, 30)
  );

  const [priceRub, setPriceRub] = useState<number>(initialPriceRub || 1290);
  const [packedWeightG, setPackedWeightG] = useState<number>(
    defaultPackedWeight || 420
  );
  const [refCostCny, setRefCostCny] = useState<number>(
    initialReferenceCostCny ?? 0
  );
  const [adsPct, setAdsPct] = useState<number>(defaultAdsPct);
  const [payoutFxPct, setPayoutFxPct] = useState<number>(defaultPayoutFxPct);
  const [targetMarginPct, setTargetMarginPct] = useState<number>(
    defaultTargetMarginPct
  );
  const [returnRatePct, setReturnRatePct] = useState<number>(
    initialReturnRatePct || 12
  );
  const [fxRate, setFxRate] = useState<number>(defaultFx);
  const [speed, setSpeed] = useState<SpeedMode>("eco");

  useEffect(() => {
    setPriceRub(initialPriceRub || 1290);
    setPackedWeightG(
      Math.round((initialWeightG || 380) + Math.max((initialWeightG || 380) * 0.1, 30))
    );
    setRefCostCny(initialReferenceCostCny ?? 0);
    setReturnRatePct(initialReturnRatePct || 12);
  }, [initialPriceRub, initialWeightG, initialReferenceCostCny, initialReturnRatePct]);

  const result = useMemo(() => {
    const p = Math.max(1, priceRub || 1);
    const w = Math.max(10, packedWeightG || 10);
    const fx = Math.max(1, fxRate || 12.44);
    const ret = Math.min(0.9, Math.max(0, (returnRatePct || 0) / 100));
    const commPct = p <= 1500 ? 12 : 15;
    const rates = SHIPPING_RATES[speed];

    let group: "Extra Small" | "Budget" | "Small" | "Big";
    let base: number;
    let perG: number;
    if (p <= 1500 && w <= 500) {
      group = "Extra Small";
      [base, perG] = rates.xs;
    } else if (p <= 1500 && w <= 2000) {
      group = "Budget";
      [base, perG] = rates.bu;
    } else if (p <= 7000 && w <= 2000) {
      group = "Small";
      [base, perG] = rates.sm;
    } else {
      group = "Big";
      [base, perG] = rates.bg;
    }

    const logisticsCny = base + perG * w;
    const logisticsRub = logisticsCny * fx;
    const platformFeeRub = Math.min(200, Math.max(15, p * 0.02));
    const commRub = p * (commPct / 100);
    const adsRub = p * ((adsPct || 0) / 100);
    const payoutRub = p * ((payoutFxPct || 0) / 100);
    const targetMarginRub = p * ((targetMarginPct || 0) / 100);
    const returnLossRub = ret * (logisticsRub + 0.1 * p);

    const rows = [
      { label: `平台佣金（${commPct}%）`, rub: commRub, cny: commRub / fx },
      { label: `广告推广（${adsPct}%）`, rub: adsRub, cny: adsRub / fx },
      { label: `收款与换汇（${payoutFxPct}%）`, rub: payoutRub, cny: payoutRub / fx },
      {
        label: `跨境运费（${group} · ${speed === "eco" ? "经济型" : "标准型"}）`,
        rub: logisticsRub,
        cny: logisticsCny,
      },
      { label: "平台物流服务费（2%，15–200 ₽）", rub: platformFeeRub, cny: platformFeeRub / fx },
      { label: `退货损耗（退货率 ${returnRatePct}%）`, rub: returnLossRub, cny: returnLossRub / fx },
      { label: `预留目标净利（${targetMarginPct}%）`, rub: targetMarginRub, cny: targetMarginRub / fx },
    ];

    const totalCostExclTarget =
      commRub + adsRub + payoutRub + logisticsRub + platformFeeRub + returnLossRub;
    const purchaseCeilingCny =
      (p - totalCostExclTarget - targetMarginRub) / fx;

    const actualNetProfitCny =
      refCostCny > 0 ? (p - totalCostExclTarget) / fx - refCostCny : null;
    const actualNetMarginPct =
      actualNetProfitCny != null ? ((actualNetProfitCny * fx) / p) * 100 : null;

    const warnings: string[] = [];
    if (w > 500 && w <= 700) {
      warnings.push(
        `当前包装重 ${w} g 已跨过 500 g 红线（落入 ${group} 档，运费 ¥${logisticsCny.toFixed(1)}），若压缩包装至 ≤500 g 可立省约 ¥${(logisticsCny - (rates.xs[0] + rates.xs[1] * 490)).toFixed(1)}/单！`
      );
    }
    if (p > 1500 && p <= 1800) {
      warnings.push(
        `当前售价 ${p} ₽ 已跨过 1,500 ₽ 临界线（佣金从 12% 升至 15%，且物流从 Extra Small/Budget 跳入 ${group} 档），建议试算 1,490 ₽ 卡线方案！`
      );
    }

    return {
      group,
      commPct,
      logisticsCny,
      rows,
      purchaseCeilingCny,
      actualNetProfitCny,
      actualNetMarginPct,
      warnings,
    };
  }, [
    priceRub,
    packedWeightG,
    refCostCny,
    adsPct,
    payoutFxPct,
    targetMarginPct,
    returnRatePct,
    fxRate,
    speed,
  ]);

  const applyLineScenario = () => {
    const targetP = lineScenario?.price_rub ?? 1490;
    const targetRawW = lineScenario?.weight_g ?? 450;
    const targetPacked = Math.min(
      500,
      Math.round(targetRawW + Math.max(targetRawW * 0.1, 30))
    );
    setPriceRub(targetP);
    setPackedWeightG(targetPacked);
  };

  const resetDefaults = () => {
    setPriceRub(initialPriceRub || 1290);
    setPackedWeightG(defaultPackedWeight || 420);
    setRefCostCny(initialReferenceCostCny ?? 0);
    setAdsPct(defaultAdsPct);
    setPayoutFxPct(defaultPayoutFxPct);
    setTargetMarginPct(defaultTargetMarginPct);
    setReturnRatePct(initialReturnRatePct || 12);
    setFxRate(defaultFx);
    setSpeed("eco");
  };

  return (
    <div className="glass-l2 rounded-2xl p-5">
      <div className="flex items-center justify-between flex-wrap gap-2 mb-3.5">
        <div className="flex items-center gap-2">
          <Calculator size={16} style={{ color: "var(--accent-blue)" }} />
          <h3 className="text-[14.5px] font-semibold">
            实时采购价上限与单件利润试算器
          </h3>
          <span
            className="text-[11px] font-semibold px-2 py-0.5 rounded-full"
            style={{
              background:
                result.group === "Extra Small"
                  ? "rgba(16, 185, 129, 0.14)"
                  : "rgba(245, 158, 11, 0.14)",
              color:
                result.group === "Extra Small"
                  ? "var(--accent-emerald)"
                  : "var(--accent-amber)",
            }}
          >
            当前物流档：{result.group}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={applyLineScenario}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] font-medium cursor-pointer border-0"
            style={{
              background: "rgba(59, 130, 246, 0.12)",
              color: "var(--accent-blue)",
            }}
          >
            <Sparkles size={12} />
            <span>一键试算卡线（≤500g / ≤1500₽）</span>
          </button>
          <button
            type="button"
            onClick={resetDefaults}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] cursor-pointer"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            <RotateCcw size={11} />
            <span>重置</span>
          </button>
        </div>
      </div>

      {/* Primary Editable Inputs */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-2.5 mb-3">
        <label className="flex flex-col gap-1 text-[11.5px]" style={{ color: "var(--text-muted)" }}>
          <span>计划售价（₽）</span>
          <input
            type="number"
            value={priceRub}
            step={10}
            min={100}
            onChange={(e) => setPriceRub(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1.5 text-[14px] font-semibold"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11.5px]" style={{ color: "var(--text-muted)" }}>
          <span>含包材重量（g）</span>
          <input
            type="number"
            value={packedWeightG}
            step={10}
            min={30}
            onChange={(e) => setPackedWeightG(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1.5 text-[14px] font-semibold"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11.5px]" style={{ color: "var(--text-muted)" }}>
          <span>实际 1688 拿货价（¥）</span>
          <input
            type="number"
            value={refCostCny}
            step={1}
            min={0}
            onChange={(e) => setRefCostCny(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1.5 text-[14px] font-semibold"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11.5px]" style={{ color: "var(--text-muted)" }}>
          <span>跨境物流线路</span>
          <select
            value={speed}
            onChange={(e) => setSpeed(e.target.value as SpeedMode)}
            className="rounded-lg px-2 py-1.5 text-[13px] font-medium"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          >
            <option value="eco">经济型（24–29 天）</option>
            <option value="std">标准型（约 19 天）</option>
          </select>
        </label>
      </div>

      {/* Secondary Assumptions */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-2.5 mb-3.5">
        <label className="flex flex-col gap-1 text-[11px]" style={{ color: "var(--text-muted)" }}>
          <span>广告推广 %</span>
          <input
            type="number"
            value={adsPct}
            step={1}
            min={0}
            max={50}
            onChange={(e) => setAdsPct(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1 text-[12.5px]"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11px]" style={{ color: "var(--text-muted)" }}>
          <span>预估退货率 %</span>
          <input
            type="number"
            value={returnRatePct}
            step={0.5}
            min={0}
            max={60}
            onChange={(e) => setReturnRatePct(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1 text-[12.5px]"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11px]" style={{ color: "var(--text-muted)" }}>
          <span>目标净利率 %</span>
          <input
            type="number"
            value={targetMarginPct}
            step={1}
            min={0}
            max={60}
            onChange={(e) => setTargetMarginPct(Number(e.target.value) || 0)}
            className="num rounded-lg px-2.5 py-1 text-[12.5px]"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
        <label className="flex flex-col gap-1 text-[11px]" style={{ color: "var(--text-muted)" }}>
          <span>汇率（₽ / ¥）</span>
          <input
            type="number"
            value={fxRate}
            step={0.05}
            min={5}
            max={30}
            onChange={(e) => setFxRate(Number(e.target.value) || 12.44)}
            className="num rounded-lg px-2.5 py-1 text-[12.5px]"
            style={{
              background: "var(--pill-bg)",
              border: "1px solid var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
        </label>
      </div>

      {/* Threshold Jump Alerts */}
      {result.warnings.length > 0 && (
        <div
          className="rounded-xl p-3 mb-3.5 flex flex-col gap-1.5 text-[12.5px]"
          style={{
            background: "rgba(245, 158, 11, 0.14)",
            border: "1px solid rgba(245, 158, 11, 0.35)",
          }}
        >
          {result.warnings.map((w, i) => (
            <div key={i} className="flex items-start gap-2">
              <AlertTriangle
                size={15}
                className="shrink-0 mt-0.5"
                style={{ color: "var(--accent-amber)" }}
              />
              <span>{w}</span>
            </div>
          ))}
        </div>
      )}

      {/* Key Summary KPI Boxes */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-3 mb-3.5">
        <div
          className="rounded-xl p-3.5"
          style={{
            background:
              result.purchaseCeilingCny > 0
                ? "rgba(16, 185, 129, 0.10)"
                : "rgba(239, 68, 68, 0.10)",
            border:
              result.purchaseCeilingCny > 0
                ? "1px solid rgba(16, 185, 129, 0.28)"
                : "1px solid rgba(239, 68, 68, 0.28)",
          }}
        >
          <div className="text-[11.5px]" style={{ color: "var(--text-secondary)" }}>
            保底 {targetMarginPct}% 净利时的采购价上限
          </div>
          <div
            className="num text-[24px] font-bold mt-0.5"
            style={{
              color:
                result.purchaseCeilingCny > 0
                  ? "var(--accent-emerald)"
                  : "var(--accent-red)",
            }}
          >
            {result.purchaseCeilingCny > 0
              ? `≤ ¥${result.purchaseCeilingCny.toFixed(1)}`
              : `无法盈利（¥${result.purchaseCeilingCny.toFixed(1)}）`}
          </div>
          <div className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
            拿货价低于此线即可达成目标净利润
          </div>
        </div>

        <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
          <div className="text-[11.5px]" style={{ color: "var(--text-secondary)" }}>
            {refCostCny > 0
              ? `按拿货价 ¥${refCostCny} 实算单件净利`
              : "输入上方「1688 拿货价」立即算出单件净利"}
          </div>
          <div
            className="num text-[24px] font-bold mt-0.5"
            style={{
              color:
                result.actualNetProfitCny == null
                  ? "var(--text-muted)"
                  : result.actualNetProfitCny >= 0
                    ? "var(--accent-emerald)"
                    : "var(--accent-red)",
            }}
          >
            {result.actualNetProfitCny != null
              ? `¥${result.actualNetProfitCny.toFixed(1)}（${result.actualNetMarginPct?.toFixed(1)}%）`
              : "—"}
          </div>
          {referenceCostSource && (
            <div className="text-[11px] mt-0.5 truncate" style={{ color: "var(--text-muted)" }}>
              参考来源：{referenceCostSource}
            </div>
          )}
        </div>
      </div>

      {/* 7-Line Itemized Cost Breakdown */}
      <div className="rounded-xl p-3.5" style={{ background: "var(--pill-bg)" }}>
        <div
          className="text-[11.5px] font-semibold mb-2 flex justify-between"
          style={{ color: "var(--text-muted)" }}
        >
          <span>7 项费用逐行拆解（售价 {Math.round(priceRub).toLocaleString()} ₽ ≈ ¥{(priceRub / Math.max(1, fxRate)).toFixed(1)}）</span>
          <span>卢布 / 人民币</span>
        </div>
        <div className="flex flex-col divide-y" style={{ borderColor: "var(--border-subtle)" }}>
          {result.rows.map((r, i) => (
            <div
              key={i}
              className="flex items-center justify-between py-1.5 text-[12.5px]"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <span style={{ color: "var(--text-secondary)" }}>− {r.label}</span>
              <span className="num font-medium">
                {Math.round(r.rub).toLocaleString()} ₽{" "}
                <span style={{ color: "var(--text-muted)" }}>
                  (¥{r.cny.toFixed(1)})
                </span>
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
