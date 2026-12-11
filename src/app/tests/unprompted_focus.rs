//! `[labs] hold_unprompted_focus`: an app that takes focus on a hidden workspace
//! while the keyboard and mouse are idle does not switch the display.

use super::*;

const LAB_ON: &str = "version = 1\n[labs]\nhold_unprompted_focus = true\n";
const LAB_OFF: &str = "version = 1\n";

fn app_window(pid: i32, window_id: u32) -> crate::PhysicalWindowId {
    crate::PhysicalWindowId {
        app: AppInstanceId {
            pid,
            launched_at: 1,
        },
        window_id,
    }
}

fn input(idle: f64, command_held: bool) -> macos::RecentInput {
    macos::RecentInput {
        key_down: idle,
        mouse_down: idle,
        modifiers_changed: idle,
        command_held,
    }
}

fn focus_calls(runtime: &WorkspaceRuntime<FakeBackend>) -> Vec<u32> {
    runtime
        .backend
        .calls
        .iter()
        .filter_map(|call| match call {
            BackendCall::Focus(window) => Some(window.window_id),
            _ => None,
        })
        .collect()
}

/// Workspace 1 shows `current`; `intruder` sits parked on workspace 2 and
/// Accessibility reports it focused.
fn intruder_takes_focus(
    toml: &str,
    recent: Option<macos::RecentInput>,
) -> (WorkspaceRuntime<FakeBackend>, WorkspaceId) {
    let current = window(10);
    let intruder = app_window(3, 30);
    let target = WorkspaceId::new(2).unwrap();
    let mut backend = FakeBackend {
        focused: Some(intruder.clone()),
        frontmost: Some(intruder.app.clone()),
        recent_input: recent,
        ..FakeBackend::default()
    };
    backend.frames.insert(current.clone(), frame(50));
    backend
        .frames
        .insert(intruder.clone(), main_parked_frame(frame(500)));
    let mut seen = observation(&current, frame(50));
    seen.applications
        .extend(observation(&intruder, main_parked_frame(frame(500))).applications);
    backend.observation = Some(seen);
    let mut runtime = WorkspaceRuntime::with_backend_and_config(
        ManagementScope::Both,
        backend,
        [(intruder.clone(), frame(500))].into_iter().collect(),
        Config::parse(toml).unwrap(),
    );
    bind(&mut runtime, WorkspaceId::ONE, &current);
    bind(&mut runtime, target, &intruder);
    (runtime, target)
}

#[test]
fn an_app_that_takes_focus_while_the_user_is_idle_does_not_switch_the_display() {
    let (mut runtime, _) = intruder_takes_focus(LAB_ON, Some(input(60.0, false)));

    let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

    assert_eq!(status.active, vec![WorkspaceId::ONE, WorkspaceId::SIX]);
    assert_eq!(focus_calls(&runtime), vec![10]);
    assert!(runtime.parked.contains_key(&app_window(3, 30)));
}

#[test]
fn a_held_app_does_not_switch_the_display_on_later_cycles() {
    let (mut runtime, _) = intruder_takes_focus(LAB_ON, Some(input(60.0, false)));
    runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();
    // The app ignores the focus request and still reports its window.
    runtime.backend.focused = Some(app_window(3, 30));
    runtime.backend.frontmost = Some(app_window(3, 30).app);
    runtime.backend.advance(Duration::from_secs(2));

    let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

    assert_eq!(status.active, vec![WorkspaceId::ONE, WorkspaceId::SIX]);
}

#[test]
fn focus_the_user_asked_for_is_still_followed() {
    for recent in [input(0.4, false), input(60.0, true)] {
        let (mut runtime, target) = intruder_takes_focus(LAB_ON, Some(recent));

        let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

        assert_eq!(status.active, vec![target, WorkspaceId::SIX]);
        assert!(!focus_calls(&runtime).contains(&10));
    }
}

#[test]
fn unknown_input_timing_is_followed() {
    let (mut runtime, target) = intruder_takes_focus(LAB_ON, None);

    let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

    assert_eq!(status.active, vec![target, WorkspaceId::SIX]);
}

#[test]
fn with_the_lab_off_idle_focus_is_followed() {
    let (mut runtime, target) = intruder_takes_focus(LAB_OFF, Some(input(60.0, false)));

    let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

    assert_eq!(status.active, vec![target, WorkspaceId::SIX]);
}

#[test]
fn with_no_window_to_return_to_idle_focus_is_followed() {
    let intruder = app_window(3, 30);
    let target = WorkspaceId::new(2).unwrap();
    let mut backend = FakeBackend {
        focused: Some(intruder.clone()),
        frontmost: Some(intruder.app.clone()),
        recent_input: Some(input(60.0, false)),
        ..FakeBackend::default()
    };
    backend
        .frames
        .insert(intruder.clone(), main_parked_frame(frame(500)));
    let mut runtime = WorkspaceRuntime::with_backend_and_config(
        ManagementScope::Both,
        backend,
        [(intruder.clone(), frame(500))].into_iter().collect(),
        Config::parse(LAB_ON).unwrap(),
    );
    bind(&mut runtime, target, &intruder);

    let status = runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();

    assert_eq!(status.active, vec![target, WorkspaceId::SIX]);
}

#[test]
fn an_app_launched_right_after_input_is_not_held() {
    use crate::app::focus::launched_by_input;
    let now = 1_000_000;
    // Clicked 4.7s ago, the app started 0.6s later: the user launched it.
    assert!(launched_by_input(now - 4_100, now, 4.7));
    // Idle five minutes, the app started a second ago: nobody asked for it.
    assert!(!launched_by_input(now - 1_000, now, 300.0));
    // Running long before the last input: not a launch.
    assert!(!launched_by_input(now - 60_000, now, 5.0));
    // Launched after input but took too long to count as starting up.
    assert!(!launched_by_input(now - 31_000, now, 35.0));
    // A launch time ahead of the clock is ignored.
    assert!(!launched_by_input(now + 1, now, 5.0));
}
