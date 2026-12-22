mod card;
mod entry;
mod guidance;
mod tour;
mod widgets;

pub use entry::{empty, replay};
pub use guidance::{guidance, Target};

use crate::state::{navigation::NavTab, store::AppStore};
use gpui_kit::{App, Entity, EventEmitter, FocusHandle, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Candidate,
    Research,
    Watch,
    Passed(&'static str),
}

impl Choice {
    fn tab(self) -> NavTab {
        if self == Self::Research {
            NavTab::Research
        } else {
            NavTab::Pools
        }
    }

    fn destination(self) -> &'static str {
        match self {
            Self::Candidate => "候选池",
            Self::Research => "排队等待",
            Self::Watch => "观察池",
            Self::Passed(_) => "已淘汰",
        }
    }

    fn explanation(self) -> (&'static str, &'static str) {
        match self {
            Self::Candidate => (
                "在候选池里跟进询价",
                "准备询价或拿样的商品放在这里。加入候选不会下单或上架。",
            ),
            Self::Research => (
                "在深度调研里查看进度",
                "实际调研由助手定时领取。完成后点商品名看报告和利润试算。",
            ),
            Self::Watch => (
                "在观察池里跟踪商品",
                "在这里跟踪销量变化，确定要询价时可转入候选池。",
            ),
            Self::Passed(_) => (
                "在已淘汰里查看理由",
                "这里会显示淘汰理由。选错了，可以点「恢复选品」。",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Metrics,
    Choose,
    Reason,
    Find(Choice),
    Complete(Choice),
}

#[derive(Clone, Copy)]
pub enum Request {
    Start,
    Skip,
    Show(Step),
    Exit,
    Navigate(Target),
}

impl EventEmitter<Request> for AppStore {}

impl Request {
    fn send(self, store: &Entity<AppStore>, cx: &mut App) {
        store.update(cx, |_, cx| cx.emit(self));
    }
}

// A window-local example. It has neither a product key nor a business action.
pub struct Tutorial {
    pub step: Step,
    primary: FocusHandle,
    previous: Option<FocusHandle>,
}

impl Tutorial {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let previous = window.focused(cx);
        let primary = cx.focus_handle();
        window.focus(&primary, cx);
        Self {
            step: Step::Metrics,
            primary,
            previous,
        }
    }

    pub fn show(&mut self, step: Step, window: &mut Window, cx: &mut App) {
        self.step = step;
        window.focus(&self.primary, cx);
    }

    pub fn restore_focus(self, window: &mut Window, cx: &mut App) {
        if let Some(previous) = self.previous {
            window.focus(&previous, cx);
        } else {
            window.blur(cx);
        }
    }
}
