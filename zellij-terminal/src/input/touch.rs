use std::time::{Duration, Instant};

use winit::dpi::PhysicalPosition;
use winit::event::TouchPhase;

pub const SLOP: f64 = 16.0;
pub const LONG_PRESS: Duration = Duration::from_millis(500);

type Point = PhysicalPosition<f64>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    Tap(Point),
    LongPress(Point),
    Scroll {
        phase: TouchPhase,
        origin: Point,
        delta: Point,
    },
    Drag {
        phase: TouchPhase,
        origin: Point,
        location: Point,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn of(from: Point, to: Point) -> Self {
        if (to.x - from.x).abs() > (to.y - from.y).abs() {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }

    fn travel(self, from: Point, to: Point) -> Point {
        match self {
            Axis::Horizontal => Point::new(to.x - from.x, 0.0),
            Axis::Vertical => Point::new(0.0, to.y - from.y),
        }
    }
}

fn strayed(from: Point, to: Point, slop: f64) -> bool {
    (to.x - from.x).hypot(to.y - from.y) > slop
}

#[derive(Debug, Clone, Copy, Default)]
enum State {
    #[default]
    Idle,
    Pressed {
        origin: Point,
        since: Instant,
        quiet: bool,
    },
    Scrolling {
        origin: Point,
        last: Point,
        axis: Axis,
    },
    Dragging {
        origin: Point,
        last: Point,
    },
    Ignoring,
}

#[derive(Debug, Default)]
pub struct Recognizer {
    fingers: Vec<u64>,
    state: State,
}

impl Recognizer {
    pub fn contact(
        &mut self,
        finger: u64,
        phase: TouchPhase,
        location: Point,
        slop: f64,
        now: Instant,
    ) -> Option<Gesture> {
        match phase {
            TouchPhase::Started => self.landed(finger, location, now),
            TouchPhase::Moved => self.moved(finger, location, slop, now),
            TouchPhase::Ended => self.lifted(finger, location, slop, now),
            TouchPhase::Cancelled => self.cancelled(finger),
        }
    }

    pub fn quiet(&mut self) {
        if let State::Pressed { quiet, .. } = &mut self.state {
            *quiet = true;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn landed(&mut self, finger: u64, location: Point, now: Instant) -> Option<Gesture> {
        if !self.fingers.contains(&finger) {
            self.fingers.push(finger);
        }
        let abandoned = self.abandon();
        self.state = if self.fingers.len() > 1 {
            State::Ignoring
        } else {
            State::Pressed {
                origin: location,
                since: now,
                quiet: false,
            }
        };
        abandoned
    }

    fn moved(&mut self, finger: u64, location: Point, slop: f64, now: Instant) -> Option<Gesture> {
        if self.fingers.first() != Some(&finger) {
            return None;
        }
        match self.state {
            State::Pressed { origin, since, .. } => {
                if !strayed(origin, location, slop) {
                    return None;
                }
                if now.saturating_duration_since(since) >= LONG_PRESS {
                    self.state = State::Dragging {
                        origin,
                        last: location,
                    };
                    return Some(Gesture::Drag {
                        phase: TouchPhase::Started,
                        origin,
                        location,
                    });
                }
                let axis = Axis::of(origin, location);
                self.state = State::Scrolling {
                    origin,
                    last: location,
                    axis,
                };
                Some(Gesture::Scroll {
                    phase: TouchPhase::Started,
                    origin,
                    delta: axis.travel(origin, location),
                })
            },
            State::Scrolling { origin, last, axis } => {
                self.state = State::Scrolling {
                    origin,
                    last: location,
                    axis,
                };
                Some(Gesture::Scroll {
                    phase: TouchPhase::Moved,
                    origin,
                    delta: axis.travel(last, location),
                })
            },
            State::Dragging { origin, .. } => {
                self.state = State::Dragging {
                    origin,
                    last: location,
                };
                Some(Gesture::Drag {
                    phase: TouchPhase::Moved,
                    origin,
                    location,
                })
            },
            State::Idle | State::Ignoring => None,
        }
    }

    fn lifted(&mut self, finger: u64, location: Point, slop: f64, now: Instant) -> Option<Gesture> {
        self.fingers.retain(|down| *down != finger);
        if !self.fingers.is_empty() {
            return None;
        }
        match std::mem::take(&mut self.state) {
            State::Pressed { quiet: true, .. } => None,
            State::Pressed { origin, since, .. } => {
                if strayed(origin, location, slop) {
                    None
                } else if now.saturating_duration_since(since) >= LONG_PRESS {
                    Some(Gesture::LongPress(origin))
                } else {
                    Some(Gesture::Tap(origin))
                }
            },
            State::Scrolling { origin, last, axis } => Some(Gesture::Scroll {
                phase: TouchPhase::Ended,
                origin,
                delta: axis.travel(last, location),
            }),
            State::Dragging { origin, .. } => Some(Gesture::Drag {
                phase: TouchPhase::Ended,
                origin,
                location,
            }),
            State::Idle | State::Ignoring => None,
        }
    }

    fn cancelled(&mut self, finger: u64) -> Option<Gesture> {
        self.fingers.retain(|down| *down != finger);
        let abandoned = self.abandon();
        if !self.fingers.is_empty() {
            self.state = State::Ignoring;
        }
        abandoned
    }

    fn abandon(&mut self) -> Option<Gesture> {
        match std::mem::take(&mut self.state) {
            State::Scrolling { origin, .. } => Some(Gesture::Scroll {
                phase: TouchPhase::Cancelled,
                origin,
                delta: Point::new(0.0, 0.0),
            }),
            State::Dragging { origin, last } => Some(Gesture::Drag {
                phase: TouchPhase::Cancelled,
                origin,
                location: last,
            }),
            State::Idle | State::Pressed { .. } | State::Ignoring => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINGER: u64 = 1;
    const OTHER: u64 = 2;

    fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    struct Screen {
        recognizer: Recognizer,
        start: Instant,
    }

    impl Screen {
        fn new() -> Self {
            Self {
                recognizer: Recognizer::default(),
                start: Instant::now(),
            }
        }

        fn touch(
            &mut self,
            finger: u64,
            phase: TouchPhase,
            location: Point,
            after: u64,
        ) -> Option<Gesture> {
            self.recognizer
                .contact(finger, phase, location, SLOP, self.start + ms(after))
        }

        fn land(&mut self, location: Point, after: u64) -> Option<Gesture> {
            self.touch(FINGER, TouchPhase::Started, location, after)
        }

        fn slide(&mut self, location: Point, after: u64) -> Option<Gesture> {
            self.touch(FINGER, TouchPhase::Moved, location, after)
        }

        fn lift(&mut self, location: Point, after: u64) -> Option<Gesture> {
            self.touch(FINGER, TouchPhase::Ended, location, after)
        }
    }

    #[test]
    fn a_short_touch_that_stays_put_is_a_tap_where_it_landed() {
        let mut screen = Screen::new();
        assert_eq!(screen.land(at(100.0, 100.0), 0), None);
        assert_eq!(screen.slide(at(105.0, 103.0), 50), None);
        assert_eq!(
            screen.lift(at(105.0, 103.0), 120),
            Some(Gesture::Tap(at(100.0, 100.0)))
        );
    }

    #[test]
    fn a_finger_that_lifts_far_from_where_it_landed_is_no_tap() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(screen.lift(at(100.0, 400.0), 80), None);

        screen.land(at(100.0, 100.0), 200);
        assert_eq!(screen.lift(at(100.0, 400.0), 900), None);
    }

    #[test]
    fn a_touch_held_in_place_is_a_long_press() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(
            screen.lift(at(100.0, 100.0), 500),
            Some(Gesture::LongPress(at(100.0, 100.0)))
        );
    }

    #[test]
    fn moving_past_the_slop_scrolls_by_everything_moved_so_far() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(screen.slide(at(100.0, 116.0), 10), None);
        assert_eq!(
            screen.slide(at(100.0, 130.0), 20),
            Some(Gesture::Scroll {
                phase: TouchPhase::Started,
                origin: at(100.0, 100.0),
                delta: at(0.0, 30.0),
            })
        );
        assert_eq!(
            screen.slide(at(100.0, 125.0), 30),
            Some(Gesture::Scroll {
                phase: TouchPhase::Moved,
                origin: at(100.0, 100.0),
                delta: at(0.0, -5.0),
            })
        );
        assert_eq!(
            screen.lift(at(100.0, 120.0), 40),
            Some(Gesture::Scroll {
                phase: TouchPhase::Ended,
                origin: at(100.0, 100.0),
                delta: at(0.0, -5.0),
            })
        );
    }

    #[test]
    fn a_scroll_keeps_to_the_axis_it_started_on() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(
            screen.slide(at(104.0, 130.0), 10),
            Some(Gesture::Scroll {
                phase: TouchPhase::Started,
                origin: at(100.0, 100.0),
                delta: at(0.0, 30.0),
            })
        );
        assert_eq!(
            screen.slide(at(180.0, 135.0), 20),
            Some(Gesture::Scroll {
                phase: TouchPhase::Moved,
                origin: at(100.0, 100.0),
                delta: at(0.0, 5.0),
            })
        );

        let mut sideways = Screen::new();
        sideways.land(at(100.0, 100.0), 0);
        assert_eq!(
            sideways.slide(at(60.0, 110.0), 10),
            Some(Gesture::Scroll {
                phase: TouchPhase::Started,
                origin: at(100.0, 100.0),
                delta: at(-40.0, 0.0),
            })
        );
    }

    #[test]
    fn moving_after_a_long_press_drags_from_where_the_finger_landed() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(screen.slide(at(102.0, 101.0), 300), None);
        assert_eq!(
            screen.slide(at(140.0, 100.0), 600),
            Some(Gesture::Drag {
                phase: TouchPhase::Started,
                origin: at(100.0, 100.0),
                location: at(140.0, 100.0),
            })
        );
        assert_eq!(
            screen.slide(at(160.0, 120.0), 620),
            Some(Gesture::Drag {
                phase: TouchPhase::Moved,
                origin: at(100.0, 100.0),
                location: at(160.0, 120.0),
            })
        );
        assert_eq!(
            screen.lift(at(161.0, 121.0), 640),
            Some(Gesture::Drag {
                phase: TouchPhase::Ended,
                origin: at(100.0, 100.0),
                location: at(161.0, 121.0),
            })
        );
    }

    #[test]
    fn a_scroll_that_pauses_for_a_long_time_stays_a_scroll() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.slide(at(100.0, 130.0), 10);
        assert!(matches!(
            screen.slide(at(100.0, 140.0), 900),
            Some(Gesture::Scroll {
                phase: TouchPhase::Moved,
                ..
            })
        ));
    }

    #[test]
    fn a_second_finger_abandons_the_scroll_and_silences_both_fingers() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.slide(at(100.0, 130.0), 10);
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Started, at(300.0, 300.0), 20),
            Some(Gesture::Scroll {
                phase: TouchPhase::Cancelled,
                origin: at(100.0, 100.0),
                delta: at(0.0, 0.0),
            })
        );
        assert_eq!(screen.slide(at(100.0, 180.0), 30), None);
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Moved, at(300.0, 380.0), 30),
            None
        );
        assert_eq!(screen.lift(at(100.0, 180.0), 40), None);
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Moved, at(300.0, 420.0), 50),
            None
        );
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Ended, at(300.0, 420.0), 60),
            None
        );
    }

    #[test]
    fn a_second_finger_abandons_the_drag_where_it_last_was() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.slide(at(140.0, 100.0), 600);
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Started, at(300.0, 300.0), 610),
            Some(Gesture::Drag {
                phase: TouchPhase::Cancelled,
                origin: at(100.0, 100.0),
                location: at(140.0, 100.0),
            })
        );
    }

    #[test]
    fn two_fingers_landing_together_make_no_tap() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Started, at(300.0, 300.0), 5),
            None
        );
        assert_eq!(
            screen.touch(OTHER, TouchPhase::Ended, at(300.0, 300.0), 50),
            None
        );
        assert_eq!(screen.lift(at(100.0, 100.0), 60), None);
    }

    #[test]
    fn a_single_finger_works_again_once_every_finger_has_lifted() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.touch(OTHER, TouchPhase::Started, at(300.0, 300.0), 5);
        screen.lift(at(100.0, 100.0), 50);
        screen.touch(OTHER, TouchPhase::Ended, at(300.0, 300.0), 60);

        screen.land(at(200.0, 200.0), 100);
        assert_eq!(
            screen.lift(at(200.0, 200.0), 150),
            Some(Gesture::Tap(at(200.0, 200.0)))
        );
    }

    #[test]
    fn a_cancelled_touch_ends_its_gesture_and_makes_no_tap() {
        let mut pressed = Screen::new();
        pressed.land(at(100.0, 100.0), 0);
        assert_eq!(
            pressed.touch(FINGER, TouchPhase::Cancelled, at(100.0, 100.0), 10),
            None
        );
        assert_eq!(pressed.lift(at(100.0, 100.0), 20), None);

        let mut dragging = Screen::new();
        dragging.land(at(100.0, 100.0), 0);
        dragging.slide(at(140.0, 100.0), 600);
        assert_eq!(
            dragging.touch(FINGER, TouchPhase::Cancelled, at(150.0, 100.0), 610),
            Some(Gesture::Drag {
                phase: TouchPhase::Cancelled,
                origin: at(100.0, 100.0),
                location: at(140.0, 100.0),
            })
        );
        dragging.land(at(200.0, 200.0), 700);
        assert_eq!(
            dragging.lift(at(200.0, 200.0), 750),
            Some(Gesture::Tap(at(200.0, 200.0)))
        );
    }

    #[test]
    fn a_quiet_press_lifts_without_a_tap_but_can_still_scroll() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.recognizer.quiet();
        assert_eq!(screen.lift(at(100.0, 100.0), 50), None);

        screen.land(at(100.0, 100.0), 100);
        screen.recognizer.quiet();
        assert!(matches!(
            screen.slide(at(100.0, 140.0), 120),
            Some(Gesture::Scroll {
                phase: TouchPhase::Started,
                ..
            })
        ));
    }

    #[test]
    fn a_reset_forgets_the_fingers_that_are_down() {
        let mut screen = Screen::new();
        screen.land(at(100.0, 100.0), 0);
        screen.slide(at(100.0, 140.0), 10);
        screen.recognizer.reset();
        assert_eq!(screen.slide(at(100.0, 180.0), 20), None);
        assert_eq!(screen.lift(at(100.0, 180.0), 30), None);

        screen.land(at(200.0, 200.0), 100);
        assert_eq!(
            screen.lift(at(200.0, 200.0), 150),
            Some(Gesture::Tap(at(200.0, 200.0)))
        );
    }
}
