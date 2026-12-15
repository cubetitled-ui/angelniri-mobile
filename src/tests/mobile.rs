use smithay::backend::input::InputTime;
use wayland_client::protocol::wl_keyboard::KeyState;
use wayland_client::protocol::wl_surface::WlSurface;

use super::client::{ClientId, KeyboardEvent, TouchClientEvent};
use super::*;

fn open_window(f: &mut Fixture, id: ClientId, w: u16, h: u16) -> WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.attach_new_buffer();
    window.set_size(w, h);
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn ipc_action(f: &mut Fixture, action: niri_ipc::Action) {
    let json = serde_json::to_value(action).unwrap();
    let parsed: niri_ipc::Action = serde_json::from_value(json).unwrap();
    f.niri_state()
        .do_action(parsed.into(), false, InputTime::now());
}

fn touch_events(f: &mut Fixture, id: ClientId) -> Vec<TouchClientEvent> {
    let client = f.client(id);
    let seat = client.state.seats.values_mut().next().unwrap();
    let touch = seat.touch.as_mut().unwrap();
    let start = touch.events_looked_at;
    touch.events_looked_at = touch.events_received.len();
    touch.events_received[start..].to_vec()
}

#[test]
fn mobile_home_minimizes_single_window_and_closes_overview() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));
    f.niri().seat.add_touch();
    let id = f.add_client();
    let _surface = open_window(&mut f, id, 480, 854);

    assert!(f.niri().layout.focus().is_some());
    assert!(f.niri().layout.open_overview());
    assert!(f.niri().layout.is_overview_open());

    ipc_action(&mut f, niri_ipc::Action::MobileHome {});

    assert!(!f.niri().layout.is_overview_open());
    assert!(f.niri().layout.focus().is_none());
    assert_eq!(f.niri().layout.minimized_windows().count(), 1);
}

#[test]
fn mobile_home_switches_to_empty_workspace_when_other_windows_remain() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));
    f.niri().seat.add_touch();
    let id = f.add_client();
    let _s1 = open_window(&mut f, id, 480, 854);
    let _s2 = open_window(&mut f, id, 480, 854);

    ipc_action(&mut f, niri_ipc::Action::MobileHome {});

    assert_eq!(f.niri().layout.minimized_windows().count(), 1);
    assert!(f.niri().layout.focus().is_none());
}

#[test]
fn mobile_back_window_closes_overview_or_sends_escape() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));
    f.niri().seat.add_touch();
    let id = f.add_client();
    let surface = open_window(&mut f, id, 480, 854);

    // Clear initial enter events and ensure hotkey overlay isn't open from startup.
    let _ = f.niri().hotkey_overlay.hide();
    f.double_roundtrip(id);
    let _ = f
        .client(id)
        .state
        .surfaces
        .get_mut(&surface)
        .unwrap()
        .recent_keyboard_events()
        .count();

    // When overview is open, MobileBackWindow closes overview without sending Escape.
    assert!(f.niri().layout.open_overview());
    ipc_action(&mut f, niri_ipc::Action::MobileBackWindow {});
    f.roundtrip(id);
    assert!(!f.niri().layout.is_overview_open());
    assert_eq!(
        f.client(id)
            .state
            .surfaces
            .get_mut(&surface)
            .unwrap()
            .recent_keyboard_events()
            .filter(|e| matches!(e, KeyboardEvent::Key { .. }))
            .count(),
        0
    );

    // When overview is closed, MobileBackWindow injects Escape (evdev keycode 1).
    ipc_action(&mut f, niri_ipc::Action::MobileBackWindow {});
    f.roundtrip(id);
    let keys: Vec<_> = f
        .client(id)
        .state
        .surfaces
        .get_mut(&surface)
        .unwrap()
        .recent_keyboard_events()
        .filter_map(|e| match e {
            KeyboardEvent::Key { key, state } => Some((*key, *state)),
            _ => None,
        })
        .collect();
    assert_eq!(
        keys,
        vec![(1, KeyState::Pressed), (1, KeyState::Released)]
    );
}

#[test]
fn mobile_overview_toggles_overview() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));

    assert!(!f.niri().layout.is_overview_open());
    ipc_action(&mut f, niri_ipc::Action::MobileOverview {});
    assert!(f.niri().layout.is_overview_open());
    ipc_action(&mut f, niri_ipc::Action::MobileOverview {});
    assert!(!f.niri().layout.is_overview_open());
}

#[test]
fn send_key_and_type_text_deliver_ascii_and_cyrillic_to_client() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));
    f.niri().seat.add_touch();
    let id = f.add_client();
    let surface = open_window(&mut f, id, 480, 854);

    f.double_roundtrip(id);
    let _ = f
        .client(id)
        .state
        .surfaces
        .get_mut(&surface)
        .unwrap()
        .recent_keyboard_events()
        .count();

    ipc_action(
        &mut f,
        niri_ipc::Action::SendKey {
            keysym: "a".to_string(),
            pressed: None,
        },
    );
    ipc_action(
        &mut f,
        niri_ipc::Action::SendKey {
            keysym: "Cyrillic_a".to_string(),
            pressed: None,
        },
    );
    ipc_action(
        &mut f,
        niri_ipc::Action::TypeText {
            text: "Hi Привет!".to_string(),
        },
    );
    f.roundtrip(id);

    let keys: Vec<_> = f
        .client(id)
        .state
        .surfaces
        .get_mut(&surface)
        .unwrap()
        .recent_keyboard_events()
        .filter_map(|e| match e {
            KeyboardEvent::Key { key, state } => Some((*key, *state)),
            _ => None,
        })
        .collect();

    // 1 ('a') + 1 ('Cyrillic_a') + 10 ("Hi Привет!") = 12 taps => 24 key events.
    assert_eq!(keys.len(), 24);
    for pair in keys.chunks_exact(2) {
        assert_eq!(pair[0].1, KeyState::Pressed);
        assert_eq!(pair[1].1, KeyState::Released);
        assert_eq!(pair[0].0, pair[1].0);
    }
}

#[test]
fn inject_touch_forwards_multitouch_and_cancels_on_pinch_and_swipe() {
    let mut f = Fixture::new();
    f.add_output(1, (480, 854));
    f.niri().seat.add_touch();
    let id = f.add_client();
    let _s1 = open_window(&mut f, id, 480, 854);
    f.niri_complete_animations();
    f.double_roundtrip(id);
    let _ = touch_events(&mut f, id);

    // 1. Parallel 2-finger pan must forward wl_touch Down/Motion/Up/Frame without Cancel.
    for (act, slot, x, y) in [
        ("down", 0, 150.0, 400.0),
        ("down", 1, 330.0, 400.0),
        ("motion", 0, 150.0, 340.0),
        ("motion", 1, 330.0, 340.0),
        ("up", 0, 150.0, 340.0),
        ("up", 1, 330.0, 340.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    f.roundtrip(id);
    let evts = touch_events(&mut f, id);
    assert!(evts.contains(&TouchClientEvent::Frame));
    assert!(!evts.contains(&TouchClientEvent::Cancel));
    assert_eq!(
        evts.iter()
            .filter(|e| matches!(e, TouchClientEvent::Down { .. }))
            .count(),
        2
    );
    assert_eq!(
        evts.iter()
            .filter(|e| matches!(e, TouchClientEvent::Up { .. }))
            .count(),
        2
    );

    // 2. 2-finger pinch-in cancels client touch and opens Overview; pinch-out closes Overview.
    for (act, slot, x, y) in [
        ("down", 0, 140.0, 400.0),
        ("down", 1, 340.0, 400.0),
        ("motion", 0, 200.0, 400.0),
        ("up", 0, 200.0, 400.0),
        ("up", 1, 340.0, 400.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    f.roundtrip(id);
    let evts = touch_events(&mut f, id);
    assert!(evts.contains(&TouchClientEvent::Cancel));
    assert!(f.niri().layout.is_overview_open());

    for (act, slot, x, y) in [
        ("down", 0, 200.0, 400.0),
        ("down", 1, 280.0, 400.0),
        ("motion", 0, 120.0, 400.0),
        ("up", 0, 120.0, 400.0),
        ("up", 1, 280.0, 400.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    f.roundtrip(id);
    f.niri_complete_animations();
    assert!(!f.niri().layout.is_overview_open());

    // 3. 3-finger horizontal swipe switches column.
    let s2 = open_window(&mut f, id, 480, 854);
    f.niri_complete_animations();
    f.double_roundtrip(id);
    let _ = touch_events(&mut f, id);
    let focused_before = f.niri().layout.focus().map(|m| m.id());
    assert!(focused_before.is_some());

    // Swipe right (positive dx) switches to column on the left.
    for (act, slot, x, y) in [
        ("down", 0, 120.0, 400.0),
        ("down", 1, 160.0, 400.0),
        ("down", 2, 200.0, 400.0),
        ("motion", 0, 200.0, 400.0),
        ("motion", 1, 240.0, 400.0),
        ("motion", 2, 280.0, 400.0),
        ("up", 0, 200.0, 400.0),
        ("up", 1, 240.0, 400.0),
        ("up", 2, 280.0, 400.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    f.roundtrip(id);
    let evts = touch_events(&mut f, id);
    assert!(evts.contains(&TouchClientEvent::Cancel));
    let focused_after = f.niri().layout.focus().map(|m| m.id());
    assert_ne!(focused_after, focused_before);
    let _ = s2;

    // 4. 3-finger vertical swipe switches workspace.
    let ws_before = f.niri().layout.active_workspace().unwrap().id();
    for (act, slot, x, y) in [
        ("down", 0, 180.0, 400.0),
        ("down", 1, 240.0, 400.0),
        ("down", 2, 300.0, 400.0),
        ("motion", 0, 180.0, 320.0),
        ("motion", 1, 240.0, 320.0),
        ("motion", 2, 300.0, 320.0),
        ("up", 0, 180.0, 320.0),
        ("up", 1, 240.0, 320.0),
        ("up", 2, 300.0, 320.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    let ws_after = f.niri().layout.active_workspace().unwrap().id();
    assert_ne!(ws_after, ws_before);

    // 5. Bottom edge swipe up triggers MobileHome (clean desktop).
    ipc_action(&mut f, niri_ipc::Action::FocusWorkspaceUp {});
    assert!(f.niri().layout.focus().is_some());
    for (act, slot, x, y) in [
        ("down", 0, 240.0, 850.0),
        ("motion", 0, 240.0, 790.0),
        ("up", 0, 240.0, 790.0),
    ] {
        ipc_action(
            &mut f,
            niri_ipc::Action::InjectTouch {
                action: act.to_string(),
                slot,
                x,
                y,
            },
        );
    }
    assert!(f.niri().layout.focus().is_none());
}
