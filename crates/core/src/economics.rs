use crate::models::{CalibrationData, EconomicsConfig, LogisticsGroup};

#[derive(Debug, Clone)]
pub struct EconomicsResult {
    pub logistics_group: String,
    pub packed_weight_g: f64,
    pub logistics_cny: f64,
    pub logistics_rub: f64,
    pub platform_logistics_fee_rub: f64,
    pub commission_pct: f64,
    pub ads_pct: f64,
    pub purchase_ceiling_cny: f64,
    pub calibrated: bool,
    pub assumptions_note: String,
}

/// Computes packed weight: product weight + max(10%, 30g) per selection-strategy.md §4.1.
pub fn compute_packed_weight_g(raw_weight_g: f64) -> f64 {
    let packaging = (raw_weight_g * 0.10).max(30.0);
    raw_weight_g + packaging
}

/// Selects matching logistics group by packed weight and price.
pub fn select_logistics_group(
    groups: &[LogisticsGroup],
    packed_weight_g: f64,
    price_rub: f64,
) -> Option<&LogisticsGroup> {
    groups
        .iter()
        .find(|g| {
            packed_weight_g <= g.max_weight_g
                && g.max_price_rub.map(|max_p| price_rub <= max_p).unwrap_or(true)
        })
        .or_else(|| groups.last())
}

/// Looks up commission percentage from commission_table.
pub fn lookup_commission_pct(
    config: &EconomicsConfig,
    category: Option<&str>,
    price_rub: f64,
) -> f64 {
    // First try exact/substring category match, then wildcard "*"
    if let Some(cat) = category {
        let cat_lower = cat.to_lowercase();
        for rule in &config.commission_table {
            if rule.category_match != "*"
                && cat_lower.contains(&rule.category_match.to_lowercase())
                && rule
                    .price_max_rub
                    .map(|max_p| price_rub <= max_p)
                    .unwrap_or(true)
            {
                return rule.pct;
            }
        }
    }
    for rule in &config.commission_table {
        if rule.category_match == "*"
            && rule
                .price_max_rub
                .map(|max_p| price_rub <= max_p)
                .unwrap_or(true)
        {
            return rule.pct;
        }
    }
    15.0
}

/// Computes purchase price ceiling (CNY) per selection-strategy.md §4.1 & research-method.md §5.
///
/// Formula:
/// `ceiling_cny = (price_rub * (1 - commission - ads - payout_fx - target_margin - return_rate * return_loss_factor) - logistics_rub * (1 + return_rate) - platform_logistics_fee_rub) / fx_rub_per_cny`
pub fn calculate_purchase_ceiling(
    config: &EconomicsConfig,
    calibration: Option<&CalibrationData>,
    category: Option<&str>,
    price_rub: f64,
    raw_weight_g: f64,
    return_rate_pct: f64,
) -> EconomicsResult {
    let packed_weight_g = compute_packed_weight_g(raw_weight_g);
    let mut commission_pct = lookup_commission_pct(config, category, price_rub);
    let mut ads_pct = config.ads_pct;
    let mut logistics_multiplier = 1.0_f64;
    let mut calibrated = false;

    if let (Some(cal), Some(cat)) = (calibration, category) {
        if let Some(entry) = cal
            .by_category
            .iter()
            .find(|c| c.category.eq_ignore_ascii_case(cat) && c.orders >= 30)
        {
            commission_pct = entry.commission_pct;
            ads_pct = entry.ads_pct;
            if (entry.logistics_vs_table_pct - 100.0).abs() > 10.0 {
                logistics_multiplier = entry.logistics_vs_table_pct / 100.0;
            }
            calibrated = true;
        }
    }

    let (group_name, base_logistics_cny) =
        match select_logistics_group(&config.logistics_groups, packed_weight_g, price_rub) {
            Some(g) => (g.name.clone(), g.base_cny + g.per_g_cny * packed_weight_g),
            None => ("Custom".to_string(), 15.0),
        };

    let logistics_cny = (base_logistics_cny * logistics_multiplier * 100.0).round() / 100.0;
    let logistics_rub = logistics_cny * config.fx_rub_per_cny;

    let platform_logistics_fee_rub = (price_rub * (config.platform_logistics_fee.pct / 100.0))
        .clamp(
            config.platform_logistics_fee.min_rub,
            config.platform_logistics_fee.max_rub,
        );

    let comm_r = commission_pct / 100.0;
    let ads_r = ads_pct / 100.0;
    let fx_fee_r = config.payout_fx_pct / 100.0;
    let margin_r = config.target_margin_pct / 100.0;
    let ret_r = (return_rate_pct / 100.0).clamp(0.0, 0.95);

    let net_revenue_rub = price_rub
        * (1.0 - comm_r - ads_r - fx_fee_r - margin_r - ret_r * config.return_loss_factor);
    let total_logistics_rub = logistics_rub * (1.0 + ret_r) + platform_logistics_fee_rub;
    let ceiling_cny = ((net_revenue_rub - total_logistics_rub) / config.fx_rub_per_cny * 100.0)
        .round()
        / 100.0;

    let assumptions_note = if calibrated {
        format!(
            "实测校准：佣金 {:.1}%、推广 {:.1}%、换汇 {:.1}%、目标净利 {:.1}%",
            commission_pct, ads_pct, config.payout_fx_pct, config.target_margin_pct
        )
    } else {
        format!(
            "默认参数：佣金 {:.1}%、推广 {:.1}%、换汇 {:.1}%、目标净利 {:.1}%",
            commission_pct, ads_pct, config.payout_fx_pct, config.target_margin_pct
        )
    };

    EconomicsResult {
        logistics_group: group_name,
        packed_weight_g,
        logistics_cny,
        logistics_rub,
        platform_logistics_fee_rub,
        commission_pct,
        ads_pct,
        purchase_ceiling_cny: ceiling_cny,
        calibrated,
        assumptions_note,
    }
}

/// Computes estimated net margin percentage given a known purchase cost in CNY.
pub fn calculate_margin_at_cost(
    config: &EconomicsConfig,
    calibration: Option<&CalibrationData>,
    category: Option<&str>,
    price_rub: f64,
    raw_weight_g: f64,
    return_rate_pct: f64,
    purchase_cost_cny: f64,
) -> f64 {
    if price_rub <= 0.0 {
        return 0.0;
    }
    let econ = calculate_purchase_ceiling(
        config,
        calibration,
        category,
        price_rub,
        raw_weight_g,
        return_rate_pct,
    );
    let cost_rub = purchase_cost_cny * config.fx_rub_per_cny;
    let ret_r = (return_rate_pct / 100.0).clamp(0.0, 0.95);
    let variable_pct = (econ.commission_pct + econ.ads_pct + config.payout_fx_pct) / 100.0
        + ret_r * config.return_loss_factor;
    let total_logistics_rub = econ.logistics_rub * (1.0 + ret_r) + econ.platform_logistics_fee_rub;
    let profit_rub = price_rub * (1.0 - variable_pct) - total_logistics_rub - cost_rub;
    ((profit_rub / price_rub) * 1000.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CategoryCalibration;

    #[test]
    fn test_packed_weight_minimum_30g() {
        assert!((compute_packed_weight_g(150.0) - 180.0).abs() < 0.01);
        assert!((compute_packed_weight_g(400.0) - 440.0).abs() < 0.01);
    }

    #[test]
    fn test_extra_small_vs_small_threshold() {
        let cfg = EconomicsConfig::default();
        let r_under = calculate_purchase_ceiling(&cfg, None, None, 1290.0, 400.0, 10.0);
        assert_eq!(r_under.logistics_group, "Extra Small");
        assert!(r_under.purchase_ceiling_cny > 35.0);

        // Crossing 1,500 RUB jumps to Small logistics group
        let r_over_price = calculate_purchase_ceiling(&cfg, None, None, 1550.0, 400.0, 10.0);
        assert_eq!(r_over_price.logistics_group, "Small");

        // Crossing 500g packed weight while price <= 1,500 RUB jumps to Budget logistics group
        let r_over_weight = calculate_purchase_ceiling(&cfg, None, None, 1290.0, 480.0, 10.0);
        assert_eq!(r_over_weight.logistics_group, "Budget");
        assert!(r_over_weight.logistics_cny > r_under.logistics_cny);

        // Crossing 2,000g packed weight jumps to Big logistics group
        let r_big = calculate_purchase_ceiling(&cfg, None, None, 2200.0, 2100.0, 10.0);
        assert_eq!(r_big.logistics_group, "Big");
    }

    #[test]
    fn test_calibration_override_requires_30_orders() {
        let cfg = EconomicsConfig::default();
        let cal_low = CalibrationData {
            by_category: vec![CategoryCalibration {
                category: "Lighting".to_string(),
                ads_pct: 5.0,
                commission_pct: 10.0,
                logistics_vs_table_pct: 100.0,
                orders: 29,
            }],
            updated_at: "2026-12-14".to_string(),
        };
        let r1 = calculate_purchase_ceiling(&cfg, Some(&cal_low), Some("Lighting"), 1290.0, 400.0, 10.0);
        assert!(!r1.calibrated);
        assert_eq!(r1.ads_pct, 8.0);

        let cal_ok = CalibrationData {
            by_category: vec![CategoryCalibration {
                category: "Lighting".to_string(),
                ads_pct: 5.0,
                commission_pct: 10.0,
                logistics_vs_table_pct: 120.0,
                orders: 35,
            }],
            updated_at: "2026-12-14".to_string(),
        };
        let r2 = calculate_purchase_ceiling(&cfg, Some(&cal_ok), Some("Lighting"), 1290.0, 400.0, 10.0);
        assert!(r2.calibrated);
        assert_eq!(r2.ads_pct, 5.0);
        assert_eq!(r2.commission_pct, 10.0);
    }
}
