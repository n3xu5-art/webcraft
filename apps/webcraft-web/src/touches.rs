//! One finger is the pointer. eframe's web runner sends a press of the pointer for each finger that lands and a release for each finger that lifts: one
//! from the browser's pointer event, at that finger, and one from its touch event, at the first finger. A palm that touches the screen would then take
//! over what the first finger holds, or drop it. The desktop (egui-winit) sends them for the first finger only, and so does this.

use egui::{Event, PointerButton, Pos2, TouchId, TouchPhase};

/// The fingers that are down, the first one first.
#[derive(Default)]
pub(crate) struct Touches(Vec<TouchId>);

impl Touches {
    /// Takes the presses and releases of every finger but the first out of what the browser sent for one pass.
    pub(crate) fn one_pointer(&mut self, events: &mut Vec<Event>) {
        let all = std::mem::take(events);
        let mut rest = all.as_slice();
        while let [event, after @ ..] = rest {
            rest = after;
            match event {
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } => {
                    // A touch event's press is at the first finger. When that is one that lands now, the fingers from before are gone, and the
                    // browser never said so.
                    let first_lands = fingers(after, landed).any(|(_, at)| at == *pos);
                    if first_lands {
                        self.0.clear();
                    }
                    if self.0.is_empty() {
                        events.push(event.clone());
                    }
                }
                Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => {
                    let lifts: Vec<_> = match after {
                        [Event::PointerGone, touches @ ..] => fingers(touches, lifted).map(|(id, _)| id).collect(),
                        _ => Vec::new(),
                    };
                    if lifts.is_empty() {
                        // A pointer event's: its touch event comes next, and says which finger it is.
                        if self.0.len() < 2 {
                            events.push(event.clone());
                        }
                    } else if self.0.first().is_some_and(|first| !lifts.contains(first)) {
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

/// The fingers at the start of `events` that are in the phase `is`, with where they are: the runner sends them directly after the button.
fn fingers(events: &[Event], is: fn(TouchPhase) -> bool) -> impl Iterator<Item = (TouchId, Pos2)> {
    events.iter().map_while(move |event| match event {
        Event::Touch { id, phase, pos, .. } if is(*phase) => Some((*id, *pos)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use egui::{Modifiers, TouchDeviceId};

    use super::*;

    /// Where finger `id` is.
    fn at(id: u64) -> Pos2 {
        Pos2::new(id as f32 * 50.0, 10.0)
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn finger(id: u64, phase: TouchPhase) -> Event {
        Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos: at(id), force: None }
    }

    /// What eframe sends when finger `id` lands while `first` is the first one: the pointer event's pass, then the touch event's.
    fn land(id: u64, first: u64) -> [Vec<Event>; 2] {
        [vec![button(at(id), true)], vec![button(at(first), true), finger(id, TouchPhase::Start)]]
    }

    fn lift(id: u64, first: u64) -> [Vec<Event>; 2] {
        [vec![button(at(id), false)], vec![button(at(first), false), Event::PointerGone, finger(id, TouchPhase::End)]]
    }

    /// What is left of each pass's events: a word for each button with the finger it is at, and the fingers.
    fn left(passes: &[Vec<Event>]) -> Vec<String> {
        let mut touches = Touches::default();
        let said = |event: &Event| match event {
            Event::PointerButton { pos, pressed, .. } => format!("{}@{}", if *pressed { "press" } else { "release" }, pos.x / 50.0),
            Event::PointerGone => "gone".to_owned(),
            Event::Touch { id, .. } => id.0.to_string(),
            _ => "other".to_owned(),
        };
        let mut pass = |events: &Vec<Event>| {
            let mut events = events.clone();
            touches.one_pointer(&mut events);
            events.iter().map(said).collect::<Vec<_>>().join(" ")
        };
        passes.iter().map(&mut pass).collect()
    }

    #[test]
    fn a_second_finger_neither_presses_nor_lets_go() {
        let passes = [land(1, 1), land(2, 1), lift(2, 1), land(3, 1), lift(3, 1), lift(1, 1), land(4, 4)].concat();
        let want = ["press@1", "press@1 1", "", "2", "", "2", "", "3", "", "3", "release@1", "release@1 gone 1", "press@4", "press@4 4"];
        assert_eq!(left(&passes), want);
        // All in one pass.
        assert_eq!(left(&[passes.concat()]), [want.iter().filter(|w| !w.is_empty()).copied().collect::<Vec<_>>().join(" ")]);
    }

    #[test]
    fn the_first_finger_lets_go_also_while_another_is_down() {
        // The runner then takes the second one for the pointer.
        let passes = [land(1, 1), land(2, 1), lift(1, 1), lift(2, 2)].concat();
        assert_eq!(left(&passes), ["press@1", "press@1 1", "", "2", "", "release@1 gone 1", "release@2", "release@2 gone 2"]);
        // Two that land and lift in one touch event.
        use TouchPhase::{End, Start};
        let both = [
            vec![button(at(1), true), finger(1, Start), finger(2, Start)],
            vec![button(at(1), false), Event::PointerGone, finger(2, End), finger(1, End)],
        ];
        assert_eq!(left(&both), ["press@1 1 2", "release@1 gone 2 1"]);
    }

    #[test]
    fn a_mouse_stays_as_it_is_and_a_finger_that_vanished_blocks_nothing() {
        let mouse = [vec![button(at(0), true)], vec![button(at(0), false)]];
        assert_eq!(left(&mouse), ["press@0", "release@0"]);
        // One that the system took away, and one whose end the browser never told of.
        let passes =
            [land(1, 1).to_vec(), vec![vec![finger(1, TouchPhase::Cancel)]], land(2, 2).to_vec(), land(3, 3).to_vec(), lift(3, 3).to_vec()].concat();
        assert_eq!(left(&passes), ["press@1", "press@1 1", "1", "press@2", "press@2 2", "", "press@3 3", "release@3", "release@3 gone 3"]);
    }
}
