//! `[labs] hold_unprompted_focus`: an app that activates itself on a hidden
//! workspace while the user is idle does not drag the display there.

use super::super::*;
use super::UNPROMPTED_FOCUS_IDLE;

impl<B: WorkspaceBackend> WorkspaceRuntime<B> {
    /// Focus follow answers focus the user moved. When no key, click or
    /// modifier came in for [`UNPROMPTED_FOCUS_IDLE`], the app took focus on
    /// its own (an agent opening a browser window, a permission sheet, a
    /// background job). Keep the display where it is and give focus back to
    /// the window the user was on. With no such window to return to, the
    /// follow goes ahead so focus never sits on a window that is off screen.
    pub(in crate::app) fn hold_unprompted_focus(
        &mut self,
        focused: Option<&crate::PhysicalWindowId>,
        frontmost: Option<&AppInstanceId>,
        focus_workspace: WorkspaceId,
        visible: &[ResolvedWorkspace],
        outputs: &macos::DisplayOutputs,
    ) -> bool {
        if !self.config.labs().hold_unprompted_focus {
            return false;
        }
        let Some(input) = self.backend.recent_input() else {
            return false;
        };
        let idle = input
            .key_down
            .min(input.mouse_down)
            .min(input.modifiers_changed);
        if input.command_held || idle < UNPROMPTED_FOCUS_IDLE.as_secs_f64() {
            return false;
        }
        let Some((target, workspace)) = self.unprompted_return_target(focused, visible) else {
            return false;
        };
        if !self.request_focus(&target, [focused.cloned()]) {
            return false;
        }
        log_event!(
            "focus follow: held {:?} (frontmost {:?}) on hidden workspace {}; no input for {:.2}s, back to {:?} on workspace {}",
            focused,
            frontmost,
            focus_workspace,
            idle,
            target,
            workspace
        );
        self.guard_departure(focused.cloned(), frontmost.cloned());
        self.note_requested_shown_focus(&target, workspace, outputs);
        true
    }

    /// The window to give focus back to: the last one shown focused if it is
    /// still on a visible workspace, else the most recent window on one.
    fn unprompted_return_target(
        &mut self,
        focused: Option<&crate::PhysicalWindowId>,
        visible: &[ResolvedWorkspace],
    ) -> Option<(crate::PhysicalWindowId, WorkspaceId)> {
        let shown = self.focus.shown_focus().cloned();
        for resolved in visible {
            let candidates = self.shown_focus_candidates(resolved.workspace);
            let usable = |window: &crate::PhysicalWindowId| {
                Some(window) != focused && candidates.contains(window)
            };
            if let Some((window, _)) = shown.as_ref().filter(|(window, _)| usable(window)) {
                return Some((window.clone(), resolved.workspace));
            }
        }
        for resolved in visible {
            let candidates = self.shown_focus_candidates(resolved.workspace);
            let recent = self
                .focus
                .mru()
                .in_workspace(resolved.workspace)
                .map(|entry| entry.window.clone())
                .find(|window| Some(window) != focused && candidates.contains(window))
                .or_else(|| {
                    candidates
                        .into_iter()
                        .find(|window| Some(window) != focused)
                });
            if let Some(window) = recent {
                return Some((window, resolved.workspace));
            }
        }
        None
    }
}
