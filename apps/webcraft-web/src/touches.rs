//! One finger is the pointer. eframe's web runner sends a press of the pointer for each finger that lands and a release for each finger that lifts, all
//! at the place of the first one. A palm that touches the screen would then drop what the first finger holds. The desktop (egui-winit) sends
//! them for the first finger only, and so does this.

use egui::{Event, PointerButton, TouchId, TouchPhase};

/// The fingers that are down, the first one first.
#[derive(Default)]
pub(crate) struct Touches(Vec<TouchId>);

impl Touches {
    /// Takes the presses and releases of every finger but the first out of what the browser sent for one frame.
    pub(crate) fn one_pointer(&mut self, events: &mut Vec<Event>) {
        let all = std::mem::take(events);
        let mut rest = all.as_slice();
        while let [event, after @ ..] = rest {
            rest = after;
            match event {
                // The runner sends the button first and the fingers directly after it.
                Event::PointerButton { button: PointerButton::Primary, pressed: true, .. }
                    if !self.0.is_empty() && !ids(after, landed).is_empty() => {}
                Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => {
                    let fingers = match after {
                        [Event::PointerGone, fingers @ ..] => ids(fingers, lifted),
                        _ => Vec::new(),
                    };
                    let first_stays = self.0.first().is_some_and(|first| !fingers.contains(first));
                    if !fingers.is_empty() && first_stays {
                        rest = after.get(1..).unwrap_or_default();
                    } else {
                        events.push(event.clone());
                    }
                }
                Event::Touch { id, phase, .. } => {
                    if landed(*phase) && !self.0.contains(id) {
                        self.0.push(*id);
                    } else if lifted(*phase) {
                        self.0.retain(|down| down != id);
                    }
                    events.push(event.clone());
                }
                event => events.push(event.clone()),
            }
        }
    }
}

fn landed(phase: TouchPhase) -> bool {
    phase == TouchPhase::Start
}

fn lifted(phase: TouchPhase) -> bool {
    matches!(phase, TouchPhase::End | TouchPhase::Cancel)
}

/// The fingers at the start of `events` that are in the phase `is`.
fn ids(events: &[Event], is: fn(TouchPhase) -> bool) -> Vec<TouchId> {
    let one = |event: &Event| match event {
        Event::Touch { id, phase, .. } if is(*phase) => Some(*id),
        _ => None,
    };
    events.iter().map_while(one).collect()
}

#[cfg(test)]
mod tests {
    use egui::{Modifiers, Pos2, TouchDeviceId};

    use super::*;

    fn button(pressed: bool) -> Event {
        Event::PointerButton { pos: Pos2::ZERO, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn finger(id: u64, phase: TouchPhase) -> Event {
        Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos: Pos2::ZERO, force: None }
    }

    /// What is left of each frame's events: a letter for each button, and the fingers.
    fn left(frames: &[Vec<Event>]) -> Vec<String> {
        let mut touches = Touches::default();
        let said = |event: &Event| match event {
            Event::PointerButton { pressed, .. } => if *pressed { "press" } else { "release" }.to_owned(),
            Event::PointerGone => "gone".to_owned(),
            Event::Touch { id, .. } => id.0.to_string(),
            _ => "other".to_owned(),
        };
        let mut frame = |events: &Vec<Event>| {
            let mut events = events.clone();
            touches.one_pointer(&mut events);
            events.iter().map(said).collect::<Vec<_>>().join(" ")
        };
        frames.iter().map(&mut frame).collect()
    }

    #[test]
    fn a_second_finger_neither_presses_nor_lets_go() {
        use TouchPhase::{End, Move, Start};
        let lift = |id| vec![button(false), Event::PointerGone, finger(id, End)];
        let land = |id| vec![button(true), finger(id, Start)];
        assert_eq!(
            left(&[
                land(1),
                land(2),
                vec![Event::PointerMoved(Pos2::ZERO), finger(1, Move), finger(2, Move)],
                lift(2),
                land(3),
                lift(3),
                lift(1),
                land(4)
            ]),
            ["press 1", "2", "other 1 2", "2", "3", "3", "release gone 1", "press 4"]
        );
        // The first one lifts first: that is the release. All in one frame, and two that land or lift together.
        assert_eq!(left(&[land(1), land(2), lift(1), lift(2)]), ["press 1", "2", "release gone 1", "release gone 2"]);
        assert_eq!(left(&[[land(1), land(2), lift(2), lift(1)].concat()]), ["press 1 2 2 release gone 1"]);
        let both = vec![button(false), Event::PointerGone, finger(2, End), finger(1, End)];
        assert_eq!(left(&[vec![button(true), finger(1, Start), finger(2, Start)], both]), ["press 1 2", "release gone 2 1"]);
    }

    #[test]
    fn a_mouse_and_a_touch_the_system_takes_away_stay_as_they_are() {
        use TouchPhase::{Cancel, Start};
        assert_eq!(
            left(&[
                vec![button(true)],
                vec![button(false)],
                vec![button(true), finger(1, Start)],
                vec![finger(1, Cancel)],
                vec![button(true), finger(2, Start)]
            ]),
            ["press", "release", "press 1", "1", "press 2"]
        );
    }
}
