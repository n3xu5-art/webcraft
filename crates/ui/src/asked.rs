//! What an agent is told of publishing: the last question it asked, and the versions. Kept apart from the Publish area so
//! the agent tools build the same with and without `webcraft-publish` (the `publish` feature).

/// Where the last question an agent asked stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "publish"), expect(dead_code, reason = "only the Publish area asks questions"))]
pub(crate) enum AskAnswer {
    /// The question is open in the window.
    Waiting,
    /// The person confirmed it, with the confirm button.
    Confirmed,
    /// The person confirmed it and the host asked an owner (n3xu5): it is not live until the owner decides.
    Requested,
    /// The person closed it: Cancel or Esc. Nothing was changed.
    Declined,
}

/// The last question an agent asked, for `publish_status`.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pub(crate) answer: AskAnswer,
    /// What it asked, in words ("make draft 4 the live site").
    pub(crate) what: String,
    /// What came of it once the person confirmed: the host's answer, or why it failed.
    pub(crate) outcome: Option<String>,
}

/// A version, as an agent is told of it.
pub(crate) struct AgentVersion {
    pub(crate) id: String,
    pub(crate) label: String,
    /// `live`, `was_live` or `draft`.
    pub(crate) state: &'static str,
    pub(crate) when: String,
}
