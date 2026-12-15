//! Fork (T-958): mouse gestures. Holding the right button over a page and
//! dragging draws a stroke; letting go runs the command the stroke stands for:
//! left is Back, right is Forward, up is a new tab, down then right closes the
//! tab. The recogniser is pure: the native input sink feeds it screen points.
//! The preference `tabs.mouse-gestures` ships off.

use std::sync::atomic::{AtomicBool, Ordering};

/// A stroke must end at least this far (screen pixels) from where it began,
/// so a right click that wobbles is not a gesture.
pub const MIN_STROKE_PX: i32 = 40;
/// A direction counts once the pointer has moved this far along it since the
/// last one counted.
const STEP_PX: i32 = 20;
/// A move is horizontal or vertical only when its main axis is this many
/// times the other, so a diagonal waits for more movement.
const DOMINANCE: i32 = 2;
/// Raw direction changes kept for one stroke; a longer scribble is no
/// gesture.
const MAX_DIRECTIONS: usize = 12;
/// A leg of the stroke shorter than this (screen pixels along its axis) is
/// hand wobble, not part of the shape: a hand drawing "down" drifts sideways
/// for a step or two, which must not turn "down, right" into
/// "down, right, down, right" (T-970).
const NOISE_PX: i32 = 40;

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Mirrors `tabs.mouse-gestures`; off until the person switches it on.
pub fn set_mouse_gestures_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn mouse_gestures_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The stored value of `tabs.mouse-gestures`: only an explicit "true" is on.
pub fn mouse_gestures_value(value: Option<&str>) -> bool {
    value == Some("true")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    /// For diagnostics.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Back,
    Forward,
    CloseTab,
    NewTab,
}

impl Gesture {
    /// The command id the gesture runs.
    pub const fn command(self) -> &'static str {
        match self {
            Self::Back => "nav.back",
            Self::Forward => "nav.forward",
            Self::CloseTab => "tab.close",
            Self::NewTab => "tab.new",
        }
    }

    /// For diagnostics: the gesture, never a position or a page.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Forward => "forward",
            Self::CloseTab => "close-tab",
            Self::NewTab => "new-tab",
        }
    }
}

/// One right-button stroke in progress.
#[derive(Clone, Debug)]
pub struct StrokeRecogniser {
    start: (i32, i32),
    anchor: (i32, i32),
    last: (i32, i32),
    /// Each leg of the stroke: its direction and length along that axis.
    legs: Vec<(Direction, i32)>,
    overflowed: bool,
}

impl StrokeRecogniser {
    pub fn new(x: i32, y: i32) -> Self {
        Self {
            start: (x, y),
            anchor: (x, y),
            last: (x, y),
            legs: Vec::with_capacity(MAX_DIRECTIONS),
            overflowed: false,
        }
    }

    /// Takes the pointer's next position.
    pub fn push(&mut self, x: i32, y: i32) {
        self.last = (x, y);
        let dx = x.saturating_sub(self.anchor.0);
        let dy = y.saturating_sub(self.anchor.1);
        let (ax, ay) = (dx.saturating_abs(), dy.saturating_abs());
        let (direction, length) = if ax >= STEP_PX && ax >= ay.saturating_mul(DOMINANCE) {
            (
                if dx < 0 {
                    Direction::Left
                } else {
                    Direction::Right
                },
                ax,
            )
        } else if ay >= STEP_PX && ay >= ax.saturating_mul(DOMINANCE) {
            (
                if dy < 0 {
                    Direction::Up
                } else {
                    Direction::Down
                },
                ay,
            )
        } else {
            return;
        };
        self.anchor = (x, y);
        if let Some((last, total)) = self.legs.last_mut() {
            if *last == direction {
                *total = total.saturating_add(length);
                return;
            }
        }
        if self.legs.len() >= MAX_DIRECTIONS {
            self.overflowed = true;
        } else {
            self.legs.push((direction, length));
        }
    }

    /// The shape of the stroke: its legs without wobble. The shortest leg
    /// under [`NOISE_PX`] goes first and its neighbours join when they share
    /// a direction, so a "down" broken by a sideways twitch is one leg again.
    /// A stroke that is mostly wobble (a staircase, a scribble) has no shape.
    pub fn shape(&self) -> Vec<Direction> {
        let mut legs = self.legs.clone();
        let mut dropped: i32 = 0;
        loop {
            let shortest = legs
                .iter()
                .enumerate()
                .filter(|(_, (_, length))| *length < NOISE_PX)
                .min_by_key(|(_, (_, length))| *length)
                .map(|(index, _)| index);
            let Some(index) = shortest else {
                break;
            };
            dropped = dropped.saturating_add(legs.remove(index).1);
            if index > 0 && index < legs.len() && legs[index - 1].0 == legs[index].0 {
                let (_, length) = legs.remove(index);
                legs[index - 1].1 = legs[index - 1].1.saturating_add(length);
            }
        }
        let kept = legs
            .iter()
            .fold(0_i32, |total, (_, length)| total.saturating_add(*length));
        if dropped.saturating_mul(2) > kept {
            return Vec::new();
        }
        legs.into_iter().map(|(direction, _)| direction).collect()
    }

    /// Whether the pointer moved far enough along an axis to count at all;
    /// a plain right click has no legs.
    pub fn has_legs(&self) -> bool {
        !self.legs.is_empty()
    }

    /// The gesture the stroke drew, at the release of the button.
    pub fn finish(&self) -> Option<Gesture> {
        if self.overflowed {
            return None;
        }
        let dx = i64::from(self.last.0) - i64::from(self.start.0);
        let dy = i64::from(self.last.1) - i64::from(self.start.1);
        if dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
            < i64::from(MIN_STROKE_PX) * i64::from(MIN_STROKE_PX)
        {
            return None;
        }
        match self.shape().as_slice() {
            [Direction::Left] => Some(Gesture::Back),
            [Direction::Right] => Some(Gesture::Forward),
            [Direction::Up] => Some(Gesture::NewTab),
            [Direction::Down, Direction::Right] => Some(Gesture::CloseTab),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(points: &[(i32, i32)]) -> Option<Gesture> {
        let (first, rest) = points.split_first().expect("a stroke has a start");
        let mut recogniser = StrokeRecogniser::new(first.0, first.1);
        for (x, y) in rest {
            recogniser.push(*x, *y);
        }
        recogniser.finish()
    }

    #[test]
    fn the_four_strokes_run_their_commands() {
        assert_eq!(
            stroke(&[(500, 300), (480, 301), (440, 300), (400, 302)]),
            Some(Gesture::Back)
        );
        assert_eq!(
            stroke(&[(500, 300), (530, 299), (570, 300)]),
            Some(Gesture::Forward)
        );
        assert_eq!(
            stroke(&[(500, 300), (501, 270), (499, 240)]),
            Some(Gesture::NewTab)
        );
        assert_eq!(
            stroke(&[(500, 300), (500, 330), (502, 360), (530, 361), (570, 360)]),
            Some(Gesture::CloseTab)
        );
    }

    #[test]
    fn a_stroke_shorter_than_the_minimum_is_a_plain_right_click() {
        assert_eq!(stroke(&[(500, 300), (490, 300), (485, 301)]), None);
        assert_eq!(stroke(&[(500, 300)]), None);
        // Wobbling around the start never reaches the minimum.
        assert_eq!(
            stroke(&[(500, 300), (480, 300), (500, 300), (480, 300), (499, 300)]),
            None
        );
    }

    #[test]
    fn the_minimum_is_forty_pixels_from_the_start() {
        assert_eq!(stroke(&[(100, 100), (80, 100), (61, 100)]), None);
        assert_eq!(
            stroke(&[(100, 100), (80, 100), (60, 100)]),
            Some(Gesture::Back)
        );
    }

    #[test]
    fn a_reversed_or_unknown_stroke_is_nothing() {
        // Left then right again.
        assert_eq!(
            stroke(&[
                (500, 300),
                (460, 300),
                (420, 300),
                (470, 300),
                (520, 300),
                (560, 300)
            ]),
            None
        );
        // Down alone, and right then down, are not gestures.
        assert_eq!(stroke(&[(500, 300), (500, 340), (500, 380)]), None);
        assert_eq!(
            stroke(&[(500, 300), (540, 300), (580, 300), (580, 340), (580, 380)]),
            None
        );
    }

    #[test]
    fn a_diagonal_wait_does_not_count_until_one_axis_wins() {
        // Mostly left with some drift down is still left.
        assert_eq!(
            stroke(&[(500, 300), (470, 310), (440, 318), (420, 322)]),
            Some(Gesture::Back)
        );
        // A true diagonal never settles on a direction.
        assert_eq!(
            stroke(&[(500, 300), (520, 320), (540, 340), (560, 360)]),
            None
        );
    }

    #[test]
    fn a_hand_drawn_close_stroke_with_wobble_still_closes() {
        // T-970: drawing "down" drifts right for a step, then back left, then
        // the real right leg. The short sideways legs are wobble.
        assert_eq!(
            stroke(&[
                (500, 300),
                (501, 330),
                (524, 335),
                (523, 365),
                (502, 370),
                (503, 400),
                (540, 402),
                (590, 404),
            ]),
            Some(Gesture::CloseTab)
        );
        // A short dip down at the end of a back stroke is wobble too.
        assert_eq!(
            stroke(&[(500, 300), (460, 300), (420, 301), (419, 325)]),
            Some(Gesture::Back)
        );
        // A real second leg still counts: right then a long down is nothing.
        assert_eq!(
            stroke(&[(500, 300), (560, 300), (560, 340), (561, 400)]),
            None
        );
    }

    #[test]
    fn the_shape_names_the_legs_without_wobble() {
        let mut recogniser = StrokeRecogniser::new(500, 300);
        for (x, y) in [(500, 340), (525, 342), (526, 380), (580, 381)] {
            recogniser.push(x, y);
        }
        assert_eq!(recogniser.shape(), vec![Direction::Down, Direction::Right]);
        assert_eq!(Direction::Down.name(), "down");
    }

    #[test]
    fn a_long_scribble_is_no_gesture() {
        let mut recogniser = StrokeRecogniser::new(0, 0);
        let (mut x, mut y) = (0, 0);
        for step in 0..40 {
            if step % 2 == 0 {
                x += if (step / 2) % 2 == 0 { 30 } else { -30 };
            } else {
                y += if (step / 2) % 2 == 0 { 30 } else { -30 };
            }
            recogniser.push(x, y);
        }
        assert_eq!(recogniser.finish(), None);
    }

    #[test]
    fn extreme_coordinates_do_not_overflow() {
        let mut recogniser = StrokeRecogniser::new(i32::MIN, i32::MAX);
        recogniser.push(i32::MAX, i32::MIN);
        // Only that nothing panics: no screen has these coordinates.
        let _ = recogniser.finish();
    }

    #[test]
    fn the_preference_is_on_only_when_explicitly_true() {
        assert!(!mouse_gestures_value(None));
        assert!(!mouse_gestures_value(Some("false")));
        assert!(!mouse_gestures_value(Some("yes")));
        assert!(mouse_gestures_value(Some("true")));
    }

    #[test]
    fn gestures_name_their_commands() {
        assert_eq!(Gesture::Back.command(), "nav.back");
        assert_eq!(Gesture::Forward.command(), "nav.forward");
        assert_eq!(Gesture::CloseTab.command(), "tab.close");
        assert_eq!(Gesture::NewTab.command(), "tab.new");
    }
}
