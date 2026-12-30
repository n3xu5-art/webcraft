//! What a person would lose if the page went away now, for the browser's question.

use egui::{Event, Id, Key};

/// The text field that was typed in and still has the keyboard. Most fields, and a text on the page, reach the site only when the person leaves
/// the field, so the site isn't edited yet.
#[derive(Default)]
pub struct Typing(Option<Id>);

impl Typing {
    /// Each frame: the text field that has the keyboard, and what came in. Whether it holds words that the site may not have.
    pub fn look(&mut self, field: Option<Id>, events: &[Event]) -> bool {
        if field != self.0 {
            self.0 = field.filter(|_| events.iter().any(changes_a_text));
        }
        self.0.is_some()
    }
}

fn changes_a_text(event: &Event) -> bool {
    matches!(event, Event::Text(_) | Event::Ime(_) | Event::Paste(_) | Event::Cut)
        || matches!(event, Event::Key { key: Key::Backspace | Key::Delete, pressed: true, .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_in_a_field_count_until_the_person_leaves_it() {
        let (name, text) = (Id::unique("name"), Id::unique("text"));
        let mut typing = Typing::default();
        assert!(!typing.look(Some(name), &[]), "nothing typed");
        assert!(typing.look(Some(name), &[Event::Text("a".into())]));
        assert!(typing.look(Some(name), &[]), "still there");
        assert!(!typing.look(Some(text), &[]), "the first field gave its words to the site");
        assert!(typing.look(Some(text), &[Event::Ime(egui::ImeEvent::Commit("a".into()))]));
        assert!(!typing.look(None, &[]));
        assert!(!typing.look(None, &[Event::Text("a".into())]), "a shortcut, not a field");
    }

    #[test]
    fn a_deleted_word_counts_and_a_moved_caret_does_not() {
        let key = |key| [Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        let name = Some(Id::unique("name"));
        assert!(!Typing::default().look(name, &key(Key::ArrowLeft)));
        assert!(Typing::default().look(name, &key(Key::Backspace)));
    }
}
