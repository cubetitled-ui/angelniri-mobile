//! Mobile multitouch & edge-gesture state machine.
//!
//! Tracks active touch slots (`TouchSlot -> TouchSlotState`) so that:
//! - Normal 1-finger and multi-finger touches forward cleanly via `wl_touch` when no compositor
//!   gesture claims them.
//! - Multi-finger compositor gestures (2-finger pinch to open/close Overview, 3-finger horizontal
//!   swipe for column scrolling, 3-finger vertical swipe for workspace switching) claim the touch
//!   session and cancel client touches once recognized.
//! - 1-finger mobile edge swipes (enabled automatically when output width `<= 600` or via
//!   `input.touch.mobile-edge-gestures`) trigger `"home"`, `"overview"`, `"back"`, or `"shade"`.

use std::collections::BTreeMap;
use std::time::Duration;

use smithay::backend::input::TouchSlot;
use smithay::utils::{Logical, Point, Size};

pub const EDGE_TOP_THRESHOLD: f64 = 14.0;
pub const EDGE_BOTTOM_THRESHOLD: f64 = 14.0;
pub const EDGE_SIDE_THRESHOLD: f64 = 12.0;

pub const EDGE_SWIPE_HOME_DISTANCE: f64 = 42.0;
pub const EDGE_SWIPE_OVERVIEW_DISTANCE: f64 = 90.0;
pub const EDGE_SWIPE_OVERVIEW_HOLD: Duration = Duration::from_millis(200);
pub const EDGE_SWIPE_INWARD_DISTANCE: f64 = 40.0;
pub const EDGE_OFF_AXIS_CANCEL: f64 = 24.0;

pub const PINCH_MIN_DELTA: f64 = 40.0;
pub const PINCH_IN_MAX_RATIO: f64 = 0.75;
pub const PINCH_OUT_MIN_RATIO: f64 = 1.35;

pub const SWIPE_3F_THRESHOLD_SQ: f64 = 16.0 * 16.0;
pub const SWIPE_3F_MIN_COMMIT_DELTA: f64 = 48.0;

/// Screen edge where a touch originated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Mobile navigation action emitted by edge swipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobileNavKind {
    Home,
    Back,
    Overview,
    Shade,
}

impl MobileNavKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Back => "back",
            Self::Overview => "overview",
            Self::Shade => "shade",
        }
    }
}

/// Per-slot touch state stored while a finger is down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchSlotState {
    pub start_pos: Point<f64, Logical>,
    pub current_pos: Point<f64, Logical>,
    pub start_time: Duration,
    pub last_time: Duration,
    pub edge_origin: Option<TouchEdge>,
}

/// Current gesture recognized or being evaluated for the active touch session.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ActiveTouchGesture {
    #[default]
    None,
    PendingEdge {
        slot: TouchSlot,
        edge: TouchEdge,
        output_size: Size<f64, Logical>,
    },
    EdgeTriggered,
    Pinch2F {
        initial_distance: f64,
        triggered: bool,
    },
    Swipe3FPending {
        initial_centroid: Point<f64, Logical>,
        last_centroid: Point<f64, Logical>,
    },
    Swipe3FHorizontal {
        initial_centroid: Point<f64, Logical>,
        last_centroid: Point<f64, Logical>,
    },
    Swipe3FVertical {
        initial_centroid: Point<f64, Logical>,
        last_centroid: Point<f64, Logical>,
    },
}

/// High-level compositor action produced by `TouchGestureTracker`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchGestureAction {
    None,
    ClaimOnly {
        cancel_client: bool,
    },
    EdgeMobileNav {
        action: MobileNavKind,
        cancel_client: bool,
    },
    PinchIn {
        cancel_client: bool,
    },
    PinchOut {
        cancel_client: bool,
    },
    BeginSwipe3FHorizontal {
        centroid: Point<f64, Logical>,
        delta_x: f64,
        cancel_client: bool,
    },
    UpdateSwipe3FHorizontal {
        delta_x: f64,
        time: Duration,
    },
    EndSwipe3FHorizontal {
        total_dx: f64,
    },
    BeginSwipe3FVertical {
        centroid: Point<f64, Logical>,
        delta_y: f64,
        cancel_client: bool,
    },
    UpdateSwipe3FVertical {
        delta_y: f64,
        time: Duration,
    },
    EndSwipe3FVertical {
        total_dy: f64,
    },
}

/// Tracks all currently active touch points and recognizes mobile edge & multitouch gestures.
#[derive(Debug, Default)]
pub struct TouchGestureTracker {
    pub active_touches: BTreeMap<TouchSlot, TouchSlotState>,
    /// True once a compositor gesture has claimed this touch session and cancelled client touches.
    pub claimed: bool,
    /// True when at least one un-framed client `down`/`motion`/`up` event was forwarded.
    pub client_frame_pending: bool,
    pub gesture: ActiveTouchGesture,
}

impl TouchGestureTracker {
    /// Returns true if mobile edge gestures should be active for `output_size`.
    pub fn edge_gestures_enabled(
        configured: Option<bool>,
        output_size: Size<f64, Logical>,
    ) -> bool {
        configured.unwrap_or(output_size.w <= 600.0)
    }

    /// Classifies an output-local touch-down coordinate as originating on a screen edge, if any.
    pub fn detect_edge_origin(
        local: Point<f64, Logical>,
        output_size: Size<f64, Logical>,
    ) -> Option<TouchEdge> {
        if output_size.w <= 0.0 || output_size.h <= 0.0 {
            return None;
        }
        if local.y >= output_size.h - EDGE_BOTTOM_THRESHOLD {
            Some(TouchEdge::Bottom)
        } else if local.y <= EDGE_TOP_THRESHOLD {
            Some(TouchEdge::Top)
        } else if local.x <= EDGE_SIDE_THRESHOLD {
            Some(TouchEdge::Left)
        } else if local.x >= output_size.w - EDGE_SIDE_THRESHOLD {
            Some(TouchEdge::Right)
        } else {
            None
        }
    }

    /// Registers a touch-down in `active_touches` and transitions the gesture state.
    pub fn on_down(
        &mut self,
        slot: TouchSlot,
        pos: Point<f64, Logical>,
        local_pos: Point<f64, Logical>,
        output_size: Size<f64, Logical>,
        time: Duration,
        allow_edge: bool,
        ui_blocked: bool,
    ) -> TouchGestureAction {
        let edge_origin = if allow_edge && !ui_blocked {
            Self::detect_edge_origin(local_pos, output_size)
        } else {
            None
        };

        self.active_touches.insert(
            slot,
            TouchSlotState {
                start_pos: pos,
                current_pos: pos,
                start_time: time,
                last_time: time,
                edge_origin,
            },
        );

        if self.claimed || ui_blocked {
            return TouchGestureAction::None;
        }

        match self.active_touches.len() {
            1 => {
                self.gesture = match edge_origin {
                    Some(edge) => ActiveTouchGesture::PendingEdge {
                        slot,
                        edge,
                        output_size,
                    },
                    None => ActiveTouchGesture::None,
                };
                TouchGestureAction::None
            }
            2 => {
                if !matches!(self.gesture, ActiveTouchGesture::EdgeTriggered) {
                    if let Some(dist) = two_finger_distance(&self.active_touches) {
                        self.gesture = ActiveTouchGesture::Pinch2F {
                            initial_distance: dist,
                            triggered: false,
                        };
                    }
                }
                TouchGestureAction::None
            }
            3 => {
                if !matches!(self.gesture, ActiveTouchGesture::EdgeTriggered) {
                    if let Some(centroid) = finger_centroid(&self.active_touches) {
                        self.gesture = ActiveTouchGesture::Swipe3FPending {
                            initial_centroid: centroid,
                            last_centroid: centroid,
                        };
                    }
                }
                TouchGestureAction::None
            }
            _ => self.end_active_3f_gesture(),
        }
    }

    /// Updates `slot` position and evaluates pending/active gestures.
    pub fn on_motion(
        &mut self,
        slot: TouchSlot,
        pos: Point<f64, Logical>,
        time: Duration,
    ) -> TouchGestureAction {
        let Some(slot_state) = self.active_touches.get_mut(&slot) else {
            return TouchGestureAction::None;
        };
        slot_state.current_pos = pos;
        slot_state.last_time = time;
        let start_pos = slot_state.start_pos;
        let start_time = slot_state.start_time;

        match self.gesture {
            ActiveTouchGesture::PendingEdge {
                slot: edge_slot,
                edge,
                ..
            } if edge_slot == slot => {
                self.eval_pending_edge_motion(edge, pos - start_pos, time.saturating_sub(start_time))
            }
            ActiveTouchGesture::Pinch2F {
                initial_distance,
                triggered: false,
            } if self.active_touches.len() == 2 => {
                let Some(dist) = two_finger_distance(&self.active_touches) else {
                    return TouchGestureAction::None;
                };
                let delta = dist - initial_distance;
                if delta <= -PINCH_MIN_DELTA
                    && (initial_distance < 1.0 || dist / initial_distance <= PINCH_IN_MAX_RATIO)
                {
                    let cancel_client = self.claim();
                    self.gesture = ActiveTouchGesture::Pinch2F {
                        initial_distance,
                        triggered: true,
                    };
                    TouchGestureAction::PinchIn { cancel_client }
                } else if delta >= PINCH_MIN_DELTA
                    && (initial_distance < 1.0 || dist / initial_distance >= PINCH_OUT_MIN_RATIO)
                {
                    let cancel_client = self.claim();
                    self.gesture = ActiveTouchGesture::Pinch2F {
                        initial_distance,
                        triggered: true,
                    };
                    TouchGestureAction::PinchOut { cancel_client }
                } else {
                    TouchGestureAction::None
                }
            }
            ActiveTouchGesture::Swipe3FPending {
                initial_centroid, ..
            } if self.active_touches.len() == 3 => {
                let Some(centroid) = finger_centroid(&self.active_touches) else {
                    return TouchGestureAction::None;
                };
                let dx = centroid.x - initial_centroid.x;
                let dy = centroid.y - initial_centroid.y;
                if dx * dx + dy * dy < SWIPE_3F_THRESHOLD_SQ {
                    return TouchGestureAction::None;
                }

                let cancel_client = self.claim();
                if dx.abs() > dy.abs() {
                    self.gesture = ActiveTouchGesture::Swipe3FHorizontal {
                        initial_centroid,
                        last_centroid: centroid,
                    };
                    TouchGestureAction::BeginSwipe3FHorizontal {
                        centroid,
                        delta_x: dx,
                        cancel_client,
                    }
                } else {
                    self.gesture = ActiveTouchGesture::Swipe3FVertical {
                        initial_centroid,
                        last_centroid: centroid,
                    };
                    TouchGestureAction::BeginSwipe3FVertical {
                        centroid,
                        delta_y: dy,
                        cancel_client,
                    }
                }
            }
            ActiveTouchGesture::Swipe3FHorizontal {
                initial_centroid,
                last_centroid,
            } if self.active_touches.len() == 3 => {
                let Some(centroid) = finger_centroid(&self.active_touches) else {
                    return TouchGestureAction::None;
                };
                let delta_x = centroid.x - last_centroid.x;
                self.gesture = ActiveTouchGesture::Swipe3FHorizontal {
                    initial_centroid,
                    last_centroid: centroid,
                };
                TouchGestureAction::UpdateSwipe3FHorizontal { delta_x, time }
            }
            ActiveTouchGesture::Swipe3FVertical {
                initial_centroid,
                last_centroid,
            } if self.active_touches.len() == 3 => {
                let Some(centroid) = finger_centroid(&self.active_touches) else {
                    return TouchGestureAction::None;
                };
                let delta_y = centroid.y - last_centroid.y;
                self.gesture = ActiveTouchGesture::Swipe3FVertical {
                    initial_centroid,
                    last_centroid: centroid,
                };
                TouchGestureAction::UpdateSwipe3FVertical { delta_y, time }
            }
            _ => TouchGestureAction::None,
        }
    }

    /// Removes `slot` and finalizes any pending edge or 3-finger gesture.
    pub fn on_up(&mut self, slot: TouchSlot, time: Duration) -> TouchGestureAction {
        let removed = self.active_touches.remove(&slot);
        let mut action = TouchGestureAction::None;

        match self.gesture {
            ActiveTouchGesture::PendingEdge {
                slot: edge_slot,
                edge: TouchEdge::Bottom,
                ..
            } if edge_slot == slot => {
                if let Some(st) = removed {
                    let dy = st.current_pos.y - st.start_pos.y;
                    let elapsed = time.max(st.last_time).saturating_sub(st.start_time);
                    if dy <= -EDGE_SWIPE_HOME_DISTANCE {
                        let cancel_client = self.claim();
                        self.gesture = ActiveTouchGesture::EdgeTriggered;
                        let kind = if dy <= -EDGE_SWIPE_OVERVIEW_DISTANCE
                            && elapsed >= EDGE_SWIPE_OVERVIEW_HOLD
                        {
                            MobileNavKind::Overview
                        } else {
                            MobileNavKind::Home
                        };
                        action = TouchGestureAction::EdgeMobileNav {
                            action: kind,
                            cancel_client,
                        };
                    }
                }
            }
            ActiveTouchGesture::Swipe3FHorizontal { .. } if self.active_touches.len() < 3 => {
                action = self.end_active_3f_gesture();
            }
            ActiveTouchGesture::Swipe3FVertical { .. } if self.active_touches.len() < 3 => {
                action = self.end_active_3f_gesture();
            }
            _ => (),
        }

        if self.active_touches.is_empty() {
            self.reset();
        } else if !self.claimed {
            self.gesture = match self.active_touches.len() {
                2 => two_finger_distance(&self.active_touches).map_or(
                    ActiveTouchGesture::None,
                    |initial_distance| ActiveTouchGesture::Pinch2F {
                        initial_distance,
                        triggered: false,
                    },
                ),
                _ => ActiveTouchGesture::None,
            };
        }

        action
    }

    /// Clears all active slots and ends any ongoing 3-finger layout gesture.
    pub fn on_cancel(&mut self) -> TouchGestureAction {
        let action = self.end_active_3f_gesture();
        self.active_touches.clear();
        self.reset();
        action
    }

    fn eval_pending_edge_motion(
        &mut self,
        edge: TouchEdge,
        delta: Point<f64, Logical>,
        elapsed: Duration,
    ) -> TouchGestureAction {
        match edge {
            TouchEdge::Bottom => {
                if delta.x.abs() > delta.y.abs()
                    && delta.x.abs() >= EDGE_OFF_AXIS_CANCEL
                    && delta.y > -EDGE_SWIPE_HOME_DISTANCE
                {
                    self.gesture = ActiveTouchGesture::None;
                    return TouchGestureAction::None;
                }
                if delta.y <= -EDGE_SWIPE_HOME_DISTANCE {
                    let cancel_client = self.claim();
                    if delta.y <= -EDGE_SWIPE_OVERVIEW_DISTANCE
                        && elapsed >= EDGE_SWIPE_OVERVIEW_HOLD
                    {
                        self.gesture = ActiveTouchGesture::EdgeTriggered;
                        return TouchGestureAction::EdgeMobileNav {
                            action: MobileNavKind::Overview,
                            cancel_client,
                        };
                    }
                    return TouchGestureAction::ClaimOnly { cancel_client };
                }
                TouchGestureAction::None
            }
            TouchEdge::Top => {
                if delta.x.abs() > delta.y.abs()
                    && delta.x.abs() >= EDGE_OFF_AXIS_CANCEL
                    && delta.y < EDGE_SWIPE_INWARD_DISTANCE
                {
                    self.gesture = ActiveTouchGesture::None;
                    return TouchGestureAction::None;
                }
                if delta.y >= EDGE_SWIPE_INWARD_DISTANCE {
                    let cancel_client = self.claim();
                    self.gesture = ActiveTouchGesture::EdgeTriggered;
                    return TouchGestureAction::EdgeMobileNav {
                        action: MobileNavKind::Shade,
                        cancel_client,
                    };
                }
                TouchGestureAction::None
            }
            TouchEdge::Left => {
                if delta.y.abs() > delta.x.abs()
                    && delta.y.abs() >= EDGE_OFF_AXIS_CANCEL
                    && delta.x < EDGE_SWIPE_INWARD_DISTANCE
                {
                    self.gesture = ActiveTouchGesture::None;
                    return TouchGestureAction::None;
                }
                if delta.x >= EDGE_SWIPE_INWARD_DISTANCE {
                    let cancel_client = self.claim();
                    self.gesture = ActiveTouchGesture::EdgeTriggered;
                    return TouchGestureAction::EdgeMobileNav {
                        action: MobileNavKind::Back,
                        cancel_client,
                    };
                }
                TouchGestureAction::None
            }
            TouchEdge::Right => {
                if delta.y.abs() > delta.x.abs()
                    && delta.y.abs() >= EDGE_OFF_AXIS_CANCEL
                    && delta.x > -EDGE_SWIPE_INWARD_DISTANCE
                {
                    self.gesture = ActiveTouchGesture::None;
                    return TouchGestureAction::None;
                }
                if delta.x <= -EDGE_SWIPE_INWARD_DISTANCE {
                    let cancel_client = self.claim();
                    self.gesture = ActiveTouchGesture::EdgeTriggered;
                    return TouchGestureAction::EdgeMobileNav {
                        action: MobileNavKind::Back,
                        cancel_client,
                    };
                }
                TouchGestureAction::None
            }
        }
    }

    fn end_active_3f_gesture(&mut self) -> TouchGestureAction {
        let action = match self.gesture {
            ActiveTouchGesture::Swipe3FHorizontal {
                initial_centroid,
                last_centroid,
            } => TouchGestureAction::EndSwipe3FHorizontal {
                total_dx: last_centroid.x - initial_centroid.x,
            },
            ActiveTouchGesture::Swipe3FVertical {
                initial_centroid,
                last_centroid,
            } => TouchGestureAction::EndSwipe3FVertical {
                total_dy: last_centroid.y - initial_centroid.y,
            },
            _ => TouchGestureAction::None,
        };
        if !matches!(action, TouchGestureAction::None) {
            self.gesture = ActiveTouchGesture::None;
        }
        action
    }

    fn claim(&mut self) -> bool {
        let was_claimed = self.claimed;
        self.claimed = true;
        !was_claimed
    }

    fn reset(&mut self) {
        self.claimed = false;
        self.gesture = ActiveTouchGesture::None;
    }
}

fn two_finger_distance(touches: &BTreeMap<TouchSlot, TouchSlotState>) -> Option<f64> {
    let mut it = touches.values();
    let a = it.next()?;
    let b = it.next()?;
    if it.next().is_some() {
        return None;
    }
    let dx = a.current_pos.x - b.current_pos.x;
    let dy = a.current_pos.y - b.current_pos.y;
    Some((dx * dx + dy * dy).sqrt())
}

fn finger_centroid(touches: &BTreeMap<TouchSlot, TouchSlotState>) -> Option<Point<f64, Logical>> {
    if touches.is_empty() {
        return None;
    }
    let (sum_x, sum_y) = touches.values().fold((0.0, 0.0), |(sx, sy), s| {
        (sx + s.current_pos.x, sy + s.current_pos.y)
    });
    let n = touches.len() as f64;
    Some(Point::from((sum_x / n, sum_y / n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(id: u32) -> TouchSlot {
        Some(id).into()
    }

    fn pt(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }

    fn phone() -> Size<f64, Logical> {
        Size::new(480.0, 854.0)
    }

    #[test]
    fn edge_gestures_enabled_rules() {
        assert!(TouchGestureTracker::edge_gestures_enabled(None, phone()));
        assert!(TouchGestureTracker::edge_gestures_enabled(
            None,
            Size::from((600.0, 900.0))
        ));
        assert!(!TouchGestureTracker::edge_gestures_enabled(
            None,
            Size::from((1280.0, 800.0))
        ));
        assert!(TouchGestureTracker::edge_gestures_enabled(
            Some(true),
            Size::from((1280.0, 800.0))
        ));
        assert!(!TouchGestureTracker::edge_gestures_enabled(
            Some(false),
            phone()
        ));
    }

    #[test]
    fn slot_tracking_and_edge_swipes() {
        let mut t = TouchGestureTracker::default();

        // Bottom edge swipe up -> Home
        let s0 = slot(0);
        assert_eq!(
            t.on_down(s0, pt(240.0, 850.0), pt(240.0, 850.0), phone(), Duration::from_millis(0), true, false),
            TouchGestureAction::None
        );
        assert_eq!(t.active_touches.len(), 1);
        assert_eq!(t.active_touches[&s0].edge_origin, Some(TouchEdge::Bottom));

        assert_eq!(
            t.on_motion(s0, pt(240.0, 800.0), Duration::from_millis(40)),
            TouchGestureAction::ClaimOnly { cancel_client: true }
        );
        assert!(t.claimed);

        assert_eq!(
            t.on_up(s0, Duration::from_millis(70)),
            TouchGestureAction::EdgeMobileNav {
                action: MobileNavKind::Home,
                cancel_client: false,
            }
        );
        assert!(t.active_touches.is_empty());
        assert!(!t.claimed);

        // Bottom edge long swipe up + hold -> Overview
        assert_eq!(
            t.on_down(s0, pt(240.0, 845.0), pt(240.0, 845.0), phone(), Duration::from_millis(100), true, false),
            TouchGestureAction::None
        );
        assert_eq!(
            t.on_motion(s0, pt(240.0, 740.0), Duration::from_millis(350)),
            TouchGestureAction::EdgeMobileNav {
                action: MobileNavKind::Overview,
                cancel_client: true,
            }
        );
        assert_eq!(t.on_up(s0, Duration::from_millis(370)), TouchGestureAction::None);

        // Left edge swipe right -> Back
        assert_eq!(
            t.on_down(s0, pt(6.0, 400.0), pt(6.0, 400.0), phone(), Duration::from_millis(400), true, false),
            TouchGestureAction::None
        );
        assert_eq!(
            t.on_motion(s0, pt(52.0, 400.0), Duration::from_millis(430)),
            TouchGestureAction::EdgeMobileNav {
                action: MobileNavKind::Back,
                cancel_client: true,
            }
        );
        assert_eq!(t.on_up(s0, Duration::from_millis(440)), TouchGestureAction::None);

        // Right edge swipe left -> Back
        assert_eq!(
            t.on_down(s0, pt(474.0, 400.0), pt(474.0, 400.0), phone(), Duration::from_millis(500), true, false),
            TouchGestureAction::None
        );
        assert_eq!(
            t.on_motion(s0, pt(428.0, 400.0), Duration::from_millis(530)),
            TouchGestureAction::EdgeMobileNav {
                action: MobileNavKind::Back,
                cancel_client: true,
            }
        );
        assert_eq!(t.on_up(s0, Duration::from_millis(540)), TouchGestureAction::None);

        // Top edge swipe down -> Shade
        assert_eq!(
            t.on_down(s0, pt(240.0, 8.0), pt(240.0, 8.0), phone(), Duration::from_millis(600), true, false),
            TouchGestureAction::None
        );
        assert_eq!(
            t.on_motion(s0, pt(240.0, 56.0), Duration::from_millis(630)),
            TouchGestureAction::EdgeMobileNav {
                action: MobileNavKind::Shade,
                cancel_client: true,
            }
        );
        assert_eq!(t.on_up(s0, Duration::from_millis(640)), TouchGestureAction::None);
    }

    #[test]
    fn edge_off_axis_releases_to_client() {
        let mut t = TouchGestureTracker::default();
        let s0 = slot(0);
        t.on_down(s0, pt(8.0, 400.0), pt(8.0, 400.0), phone(), Duration::from_millis(0), true, false);
        // Vertical scroll near left edge should cancel edge detection, not claim touch.
        assert_eq!(
            t.on_motion(s0, pt(10.0, 435.0), Duration::from_millis(20)),
            TouchGestureAction::None
        );
        assert!(!t.claimed);
        assert_eq!(
            t.on_motion(s0, pt(60.0, 435.0), Duration::from_millis(40)),
            TouchGestureAction::None
        );
        assert!(!t.claimed);
    }

    #[test]
    fn two_finger_pinch_and_parallel_pan() {
        let mut t = TouchGestureTracker::default();
        let s0 = slot(0);
        let s1 = slot(1);

        // Parallel 2-finger pan must NOT trigger pinch (forwarded to client).
        t.on_down(s0, pt(150.0, 400.0), pt(150.0, 400.0), phone(), Duration::from_millis(0), true, false);
        t.on_down(s1, pt(330.0, 400.0), pt(330.0, 400.0), phone(), Duration::from_millis(0), true, false);
        assert_eq!(
            t.on_motion(s0, pt(150.0, 320.0), Duration::from_millis(20)),
            TouchGestureAction::None
        );
        assert_eq!(
            t.on_motion(s1, pt(330.0, 320.0), Duration::from_millis(20)),
            TouchGestureAction::None
        );
        assert!(!t.claimed);
        t.on_up(s0, Duration::from_millis(30));
        t.on_up(s1, Duration::from_millis(30));

        // Pinch-in: 200px apart -> 80px apart
        t.on_down(s0, pt(140.0, 400.0), pt(140.0, 400.0), phone(), Duration::from_millis(100), true, false);
        t.on_down(s1, pt(340.0, 400.0), pt(340.0, 400.0), phone(), Duration::from_millis(100), true, false);
        assert_eq!(
            t.on_motion(s0, pt(200.0, 400.0), Duration::from_millis(120)),
            TouchGestureAction::PinchIn { cancel_client: true }
        );
        // Fires only once per pinch
        assert_eq!(
            t.on_motion(s1, pt(280.0, 400.0), Duration::from_millis(125)),
            TouchGestureAction::None
        );
        t.on_up(s0, Duration::from_millis(140));
        t.on_up(s1, Duration::from_millis(140));
        assert!(!t.claimed);

        // Pinch-out: 80px apart -> 220px apart
        t.on_down(s0, pt(200.0, 400.0), pt(200.0, 400.0), phone(), Duration::from_millis(200), true, false);
        t.on_down(s1, pt(280.0, 400.0), pt(280.0, 400.0), phone(), Duration::from_millis(200), true, false);
        assert_eq!(
            t.on_motion(s0, pt(130.0, 400.0), Duration::from_millis(220)),
            TouchGestureAction::PinchOut { cancel_client: true }
        );
    }

    #[test]
    fn three_finger_swipes() {
        let mut t = TouchGestureTracker::default();
        let (s0, s1, s2) = (slot(0), slot(1), slot(2));

        // 3-finger horizontal swipe
        t.on_down(s0, pt(200.0, 400.0), pt(200.0, 400.0), phone(), Duration::from_millis(0), true, false);
        t.on_down(s1, pt(240.0, 400.0), pt(240.0, 400.0), phone(), Duration::from_millis(0), true, false);
        t.on_down(s2, pt(280.0, 400.0), pt(280.0, 400.0), phone(), Duration::from_millis(0), true, false);

        let act = t.on_motion(s0, pt(150.0, 400.0), Duration::from_millis(10));
        assert!(matches!(
            act,
            TouchGestureAction::BeginSwipe3FHorizontal { cancel_client: true, .. }
        ));
        assert!(matches!(
            t.on_motion(s1, pt(190.0, 400.0), Duration::from_millis(10)),
            TouchGestureAction::UpdateSwipe3FHorizontal { .. }
        ));
        assert!(matches!(
            t.on_motion(s2, pt(230.0, 400.0), Duration::from_millis(10)),
            TouchGestureAction::UpdateSwipe3FHorizontal { .. }
        ));
        let end = t.on_up(s0, Duration::from_millis(20));
        assert!(matches!(
            end,
            TouchGestureAction::EndSwipe3FHorizontal { total_dx } if total_dx < -40.0
        ));
        // Lifting remaining fingers keeps session claimed until all up
        assert!(t.claimed);
        t.on_up(s1, Duration::from_millis(25));
        t.on_up(s2, Duration::from_millis(30));
        assert!(!t.claimed);

        // 3-finger vertical swipe
        t.on_down(s0, pt(200.0, 400.0), pt(200.0, 400.0), phone(), Duration::from_millis(100), true, false);
        t.on_down(s1, pt(240.0, 400.0), pt(240.0, 400.0), phone(), Duration::from_millis(100), true, false);
        t.on_down(s2, pt(280.0, 400.0), pt(280.0, 400.0), phone(), Duration::from_millis(100), true, false);
        let act = t.on_motion(s0, pt(200.0, 340.0), Duration::from_millis(110));
        assert!(matches!(
            act,
            TouchGestureAction::BeginSwipe3FVertical { cancel_client: true, .. }
        ));
        assert!(matches!(
            t.on_motion(s1, pt(240.0, 340.0), Duration::from_millis(110)),
            TouchGestureAction::UpdateSwipe3FVertical { .. }
        ));
        assert!(matches!(
            t.on_motion(s2, pt(280.0, 340.0), Duration::from_millis(110)),
            TouchGestureAction::UpdateSwipe3FVertical { .. }
        ));
        let end = t.on_up(s2, Duration::from_millis(120));
        assert!(matches!(
            end,
            TouchGestureAction::EndSwipe3FVertical { total_dy } if total_dy < -40.0
        ));
    }
}
