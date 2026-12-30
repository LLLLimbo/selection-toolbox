use gpui_kit::{App, KeyBinding};

gpui_kit::actions!(
    explore_triage,
    [
        TogglePass,
        ActionWatch,
        ActionResearch,
        ActionCandidate,
        ToggleDetailDrawer,
        NavigatePrevious,
        NavigateNext,
        UndoDecision,
        DismissOverlays,
        PickPass1,
        PickPass2,
        PickPass3,
        PickPass4,
        PickPass5,
        PickPass6,
        PickPass7,
    ]
);

pub fn bind_explore_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let undo_key = "cmd-z";
    #[cfg(not(target_os = "macos"))]
    let undo_key = "ctrl-z";

    cx.bind_keys([
        KeyBinding::new("x", TogglePass, Some("ExploreTriage")),
        KeyBinding::new("w", ActionWatch, Some("ExploreTriage")),
        KeyBinding::new("r", ActionResearch, Some("ExploreTriage")),
        KeyBinding::new("c", ActionCandidate, Some("ExploreTriage")),
        KeyBinding::new("space", ToggleDetailDrawer, Some("ExploreTriage")),
        KeyBinding::new("i", ToggleDetailDrawer, Some("ExploreTriage")),
        KeyBinding::new("left", NavigatePrevious, Some("ExploreTriage")),
        KeyBinding::new("right", NavigateNext, Some("ExploreTriage")),
        KeyBinding::new(undo_key, UndoDecision, Some("ExploreTriage")),
        KeyBinding::new("escape", DismissOverlays, Some("ExploreTriage")),
        KeyBinding::new("1", PickPass1, Some("ExploreTriage")),
        KeyBinding::new("2", PickPass2, Some("ExploreTriage")),
        KeyBinding::new("3", PickPass3, Some("ExploreTriage")),
        KeyBinding::new("4", PickPass4, Some("ExploreTriage")),
        KeyBinding::new("5", PickPass5, Some("ExploreTriage")),
        KeyBinding::new("6", PickPass6, Some("ExploreTriage")),
        KeyBinding::new("7", PickPass7, Some("ExploreTriage")),
    ]);
}
