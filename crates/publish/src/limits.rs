//! Publishing's limits, as the person set them in `[limits.publish]` (design §38): the default named beside each unless they
//! changed it, and no limit where they set 0.

use webcraft_model::limits::{current, most, most_bytes};

/// The largest file read back from a host ([`crate::store::MAX_GET_BYTES`] by default).
pub(crate) fn file_bytes() -> u64 {
    most_bytes(current().publish.file_bytes)
}

/// The largest answer to a file read back through an API that sends it as base64, with room for the JSON around it.
pub(crate) fn blob_answer_bytes() -> u64 {
    file_bytes().saturating_mul(4) / 3 + 4096
}

/// The largest answer a host's API gives.
pub(crate) fn answer_bytes() -> u64 {
    most_bytes(current().publish.answer_bytes)
}

/// The largest page of a listing.
pub(crate) fn listing_bytes() -> u64 {
    most_bytes(current().publish.listing_bytes)
}

/// The most pages of a listing read.
pub(crate) fn listing_pages() -> usize {
    most(current().publish.listing_pages)
}

/// How many folders deep a listing goes.
pub(crate) fn listing_depth() -> usize {
    most(current().publish.listing_depth)
}

/// The most pages of a Netlify site's deploys read.
pub(crate) fn netlify_pages() -> usize {
    most(current().publish.netlify_pages)
}

/// The most pages of a site's versions read from n3xu5.
pub(crate) fn version_pages() -> usize {
    most(current().publish.version_pages)
}

/// The most pages of a site's notes read from n3xu5.
pub(crate) fn note_pages() -> usize {
    most(current().publish.note_pages)
}

/// The most versions in a folder's index.
pub(crate) fn index_entries() -> usize {
    most(current().publish.index_entries)
}

/// The largest index of versions read.
pub(crate) fn index_bytes() -> usize {
    most(current().publish.index_bytes)
}

/// The most pictures written into one page of notes.
pub(crate) fn inlined_bytes() -> usize {
    most(current().publish.inlined_bytes)
}

/// The largest answer a sign-in provider gives while publishing.
pub(crate) fn sign_in_answer_bytes() -> u64 {
    most_bytes(current().publish.sign_in_answer_bytes)
}
