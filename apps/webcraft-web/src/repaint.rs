//! Gap 5 of the Quiet Ledger run: in the browser the screen sometimes lagged behind typing until another event arrived.
//!
//! The fork's web runner does repaint on every keyboard, text and IME event it receives (its `text_agent` and key handlers call
//! `repaint_asap`), so the lag is not a missing repaint of the first frame. What the editor can still do is make sure a
//! frame that handled typed input is followed by one more, so anything the first frame applied late (a field's text copied
//! into a dialog's state, a validation message, the caret) is drawn without waiting for the next event.

/// Whether this frame's input was typing (text, a key, an IME composition, or a clipboard paste, cut or copy), and so
/// deserves a follow-up frame.
pub fn typed(events: &[egui::Event]) -> bool {
    events.iter().any(|e| {
        matches!(
            e,
            egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Copy
        )
    })
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn typing_wants_a_follow_up_frame() {
        assert!(typed(&[egui::Event::Text("a".into())]));
        assert!(typed(&[egui::Event::PointerGone, egui::Event::Paste("x".into())]));
        assert!(typed(&[egui::Event::Ime(egui::ImeEvent::Commit("a".into()))]));
    }

    #[test]
    fn pointer_movement_does_not() {
        assert!(!typed(&[]));
        assert!(!typed(&[egui::Event::PointerMoved(egui::pos2(1.0, 2.0)), egui::Event::PointerGone]));
    }
}
