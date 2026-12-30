pub fn tier_label(tier: &str) -> &str {
    match tier {
        "main" => "主推",
        "early" => "提前布局",
        "secondary" => "次推",
        "watch" => "观察",
        other => other,
    }
}

pub fn decision_label(decision: &str) -> &str {
    match decision {
        "candidate" => "已入候选",
        "watch" => "观察中",
        "research" => "已深度调研",
        "pass" => "已淘汰",
        other => other,
    }
}
