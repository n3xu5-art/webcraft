#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use webcraft_model::{Compare, Flow, Input, Node, NodeKind, Port, Trigger};

use super::{How, Layout, Who, layout};

fn flow(start: Option<&str>, nodes: Vec<Node>) -> Flow {
    Flow { id: "f".into(), trigger: Trigger::Form, start: start.map(str::to_owned), nodes, access: Default::default() }
}

fn notify(id: &str) -> Node {
    Node::new(id, NodeKind::Notify { subject: "s".into() })
}

fn at(layout: &Layout, id: &str) -> (usize, usize, How) {
    let place = layout.of(&Who::Node(id.to_owned())).expect("placed");
    (place.column, place.row, place.how)
}

/// all -> loop (each: gate, done: bye); gate (then: tell, else: other); a value feeds gate; spare is alone.
fn branching() -> Flow {
    flow(
        Some("all"),
        vec![
            Node::new("all", NodeKind::List { collection: "messages".into(), filter: None, limit: 5 }).then(Port::Next, "loop"),
            Node::new("loop", NodeKind::ForEach).then(Port::Each, "gate").then(Port::Done, "bye"),
            Node::new("gate", NodeKind::If { op: Compare::Eq })
                .then(Port::Then, "tell")
                .then(Port::Else, "other")
                .with_input("left", Input::wire("seed", "value")),
            notify("tell"),
            notify("other"),
            Node::new("bye", NodeKind::Respond { response: webcraft_model::Response::Redirect { to: "/".into() } }),
            Node::new("seed", NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "x".into() } }),
            notify("spare"),
        ],
    )
}

#[test]
fn columns_follow_the_next_depth_with_the_trigger_alone_in_column_zero() {
    let l = layout(&branching());
    assert_eq!(l.of(&Who::Trigger).map(|p| (p.column, p.row)), Some((0, 0)));
    assert_eq!(at(&l, "all"), (1, 0, How::Reached));
    assert_eq!(at(&l, "loop"), (2, 0, How::Reached));
    // each and done are both one deeper, in run order.
    assert_eq!(at(&l, "gate"), (3, 0, How::Reached));
    assert_eq!(at(&l, "bye"), (3, 1, How::Reached));
    assert_eq!(at(&l, "tell"), (4, 0, How::Reached));
    assert_eq!(at(&l, "other"), (4, 1, How::Reached));
}

#[test]
fn a_node_that_only_feeds_data_is_one_column_left_of_its_first_user_and_the_rest_are_not_run() {
    let l = layout(&branching());
    assert_eq!(at(&l, "seed"), (2, 1, How::Feeder), "gate is in column 3");
    assert_eq!(l.not_run, Some(5));
    assert_eq!(at(&l, "spare"), (5, 0, How::NotRun));
    assert_eq!(l.columns, 6);
}

#[test]
fn the_trigger_keeps_column_zero_when_a_feeder_would_land_there() {
    let f = flow(
        Some("tell"),
        vec![
            notify("tell").with_input("message", Input::wire("seed", "value")),
            Node::new("seed", NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "x".into() } }),
        ],
    );
    let l = layout(&f);
    assert_eq!(at(&l, "seed"), (1, 0, How::Feeder));
    assert_eq!(at(&l, "tell"), (2, 0, How::Reached));
    assert_eq!(l.not_run, None);
    assert_eq!(l.columns, 3);
}

#[test]
fn feeders_chain_to_the_left() {
    let f = flow(
        Some("tell"),
        vec![
            notify("tell").with_input("message", Input::wire("b", "value")),
            Node::new("b", NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "x".into() } }),
            Node::new("a", NodeKind::Get { collection: "messages".into() }),
        ],
    );
    let mut f = f;
    f.nodes[1] = f.nodes[1].clone().with_input("x", Input::wire("a", "id"));
    let l = layout(&f);
    assert_eq!((at(&l, "a").0, at(&l, "b").0, at(&l, "tell").0), (1, 2, 3));
}

#[test]
fn an_empty_flow_is_the_trigger_alone_and_the_same_flow_is_laid_out_the_same_way_twice() {
    let empty = layout(&flow(None, Vec::new()));
    assert_eq!(empty.places.len(), 1);
    assert_eq!((empty.columns, empty.not_run), (1, None));
    let f = branching();
    assert_eq!(layout(&f), layout(&f));
    // A node shared by two exits is placed once, at the shallowest.
    let shared = flow(
        Some("a"),
        vec![
            Node::new("a", NodeKind::If { op: Compare::Eq }).then(Port::Then, "z").then(Port::Else, "b"),
            Node::new("b", NodeKind::ForEach).then(Port::Done, "z"),
            notify("z"),
        ],
    );
    let l = layout(&shared);
    assert_eq!(at(&l, "z").0, 2);
    assert_eq!(l.places.iter().filter(|p| p.who == Who::Node("z".into())).count(), 1);
}
