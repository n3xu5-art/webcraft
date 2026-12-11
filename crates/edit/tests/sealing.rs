//! WC-35a: an agent may raise how much of a site is sealed and never lower it; the designer may do both.

use webcraft_edit::{Command, Document, EditError, agent_keeps_sealing};
use webcraft_model::file::from_json;
use webcraft_model::{Field, FieldKind};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

fn after(commands: Vec<Command>) -> Result<(), EditError> {
    let mut doc = Document::new(from_json(LEDGER).expect("opens"));
    let before = doc.site().clone();
    for command in commands {
        doc.apply(command).expect("the designer may");
    }
    agent_keeps_sealing(&before, doc.site())
}

#[test]
fn taking_sealing_away_is_the_designers_and_adding_it_is_anyones() {
    let unwire = Command::WireInput { flow: "tip_form".into(), node: "seal".into(), input: "contact".into(), from: None };
    let why = after(vec![unwire]).expect_err("refused");
    assert!(matches!(why, EditError::Protected(_)) && why.to_string().contains("only the designer"), "{why}");
    let more = Command::AddField { collection: "checkins".into(), field: Field::new("secret", FieldKind::Sealed) };
    after(vec![more]).expect("more is fine");
    after(vec![Command::RenameCollection { from: "tips".into(), to: "letters".into() }]).expect("the same sealing under another name");
}
