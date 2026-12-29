//! The laser pointer (K), as Excalidraw's `LaserTrails`: a red trail that
//! follows the pointer while the button is down and fades within a second.
//! It is only on screen: nothing is drawn, saved or undone.
//!
//! Excalidraw fills an outline around the trail. In one opaque colour,
//! round-ended strokes of the same width come to the same picture.

use crate::paint::Renderer;
use crate::view::View;
use iced::widget::canvas::{Frame, LineCap, Path, Stroke};
use iced::{Color, Point};
use std::time::{Duration, Instant};

/// `DEFAULT_LASER_COLOR`.
const RED: Color = Color::from_rgb(1.0, 0.0, 0.0);
/// The trail's half width where it is newest, in pixels at any zoom.
const RADIUS: f32 = 2.0;
/// `DECAY_TIME`, and `DECAY_LENGTH` in points.
const DECAY: Duration = Duration::from_secs(1);
const LENGTH: usize = 50;
/// `streamline`: how much of the way to the pointer a new point is held back.
const STREAMLINE: f64 = 0.4;
/// A browser reports the pointer once a frame, a mouse here up to a thousand
/// times a second. Counted in points, the trail would then be too short to
/// see, so points closer in time than this are one.
const FRAME: Duration = Duration::from_millis(16);

/// One press of the button: where it went (in the drawing), and when.
type Trail = Vec<([f64; 2], Instant)>;

#[derive(Default)]
pub struct Trails {
    /// The one being drawn is the last.
    trails: Vec<Trail>,
}

fn ease_out(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(4)
}

/// How wide the trail is, 0 to 1, at a point `age` old with `newer` points
/// after it.
fn width(age: Duration, newer: usize) -> f32 {
    let time = 1.0 - (age.as_secs_f32() / DECAY.as_secs_f32()).min(1.0);
    let length = LENGTH.saturating_sub(newer) as f32 / LENGTH as f32;
    ease_out(time).min(ease_out(length))
}

impl Trails {
    pub fn is_empty(&self) -> bool {
        self.trails.is_empty()
    }

    pub fn clear(&mut self) {
        self.trails.clear();
    }

    pub fn start(&mut self, p: [f64; 2], now: Instant) {
        self.trails.push(vec![(p, now)]);
    }

    /// The pointer moved with the button down. A trail that faded while the
    /// pointer was held still starts again here.
    pub fn add(&mut self, p: [f64; 2], now: Instant) {
        let Some(trail) = self.trails.last_mut() else {
            return self.start(p, now);
        };
        // The first point stays where it was pressed.
        let when = match trail.last() {
            Some((_, at)) if trail.len() > 1 && now.saturating_duration_since(*at) < FRAME => {
                let at = *at;
                trail.pop();
                at
            }
            _ => now,
        };
        let from = trail.last().map_or(p, |(q, _)| *q);
        trail.push(([0, 1].map(|i| from[i] + (p[i] - from[i]) * (1.0 - STREAMLINE)), when));
    }

    /// Lets go of what has faded; whether any is left to draw.
    pub fn fade(&mut self, now: Instant) -> bool {
        for trail in &mut self.trails {
            let long = trail.len().saturating_sub(LENGTH);
            let old = trail.iter().take_while(|(_, at)| now.saturating_duration_since(*at) >= DECAY).count();
            trail.drain(..long.max(old));
        }
        self.trails.retain(|t| !t.is_empty());
        !self.is_empty()
    }

    pub fn draw(&self, frame: &mut Frame<Renderer>, view: View, now: Instant) {
        for trail in &self.trails {
            let radius = |i: usize| RADIUS * width(now.saturating_duration_since(trail[i].1), trail.len() - 1 - i);
            if let [(p, _)] = trail.as_slice() {
                frame.fill(&Path::circle(view.to_screen(*p), radius(0)), RED);
            }
            for i in 1..trail.len() {
                let line = Path::line(view.to_screen(trail[i - 1].0), view.to_screen(trail[i].0));
                let stroke = Stroke { line_cap: LineCap::Round, ..Stroke::default() };
                frame.stroke(&line, stroke.with_width(radius(i - 1) + radius(i)).with_color(RED));
            }
        }
    }
}

/// The pointer itself: a red dot with a white rim, to be seen on anything.
pub fn dot(frame: &mut Frame<Renderer>, at: Point) {
    frame.fill(&Path::circle(at, 6.0), Color::WHITE);
    frame.fill(&Path::circle(at, 4.5), RED);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trail_follows_the_pointer_and_fades() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut t = Trails::default();
        assert!(!t.fade(at(0)));
        t.start([0.0, 0.0], at(0));
        // A fast mouse: a point a millisecond, for half a second.
        for ms in 1..=500 {
            t.add([ms as f64, 0.0], at(ms));
        }
        let n = t.trails[0].len();
        assert!((25..=35).contains(&n), "{n} points: about one a frame");
        assert!(t.trails[0].last().unwrap().0[0] > 480.0, "close behind the pointer");
        // The oldest go first, then all of it.
        assert!(t.fade(at(1200)));
        assert!(t.trails[0].len() < n);
        assert!(!t.fade(at(1600)));
        // Held still that long and moved again: a new start.
        t.add([900.0, 0.0], at(2000));
        assert_eq!(t.trails, vec![vec![([900.0, 0.0], at(2000))]]);
        // Never longer than its fifty points.
        for i in 1..200 {
            t.add([900.0 + i as f64, 0.0], at(2000 + i * 20));
        }
        t.fade(at(2000));
        assert_eq!(t.trails[0].len(), LENGTH);
    }

    #[test]
    fn it_narrows_with_age_and_length() {
        assert_eq!(width(Duration::ZERO, 0), 1.0);
        assert_eq!(width(DECAY, 0), 0.0);
        assert_eq!(width(Duration::ZERO, LENGTH), 0.0);
        assert!(width(DECAY / 2, 0) > width(DECAY * 3 / 4, 0));
    }
}
