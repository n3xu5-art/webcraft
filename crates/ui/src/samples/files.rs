//! The files of `samples/`, in the program.

macro_rules! sample {
    ($path:literal) => {
        include_str!(concat!("../../../../samples/", $path))
    };
}

pub(super) const LINKS: &str = sample!("links/links.webcraft");
pub(super) const EVENT: &str = sample!("event/event.webcraft");
pub(super) const ZINE: &str = sample!("zine/zine.webcraft");
pub(super) const CYCLES: &str = sample!("cycles/cycles.webcraft");
pub(super) const BLOG: &str = sample!("blog/blog.webcraft");
pub(super) const VENUE: &str = sample!("venue/venue.webcraft");
pub(super) const CLUB: &str = sample!("club/club.webcraft");
pub(super) const TIPLINE: &str = sample!("tipline/tipline.webcraft");
pub(super) const HELPDESK: &str = sample!("helpdesk/helpdesk.webcraft");
pub(super) const FORUM: &str = sample!("forum/forum.webcraft");
pub(super) const FINDER: &str = sample!("finder/finder.webcraft");
pub(super) const TUNNEL: &str = sample!("tunnel/tunnel.webcraft");
pub(super) const MARKET: &str = sample!("market/market.webcraft");
pub(super) const CRM: &str = sample!("crm/crm.webcraft");

/// What turns the VPN service's devices into its servers' settings.
pub(super) const TUNNEL_SCRIPT: &[(&str, &str)] = &[("peers.py", sample!("tunnel/peers.py"))];

/// The zine's pictures, by the paths its pages have for them.
pub(super) const ZINE_ART: &[(&str, &str)] = &[
    ("art/cover.svg", sample!("zine/art/cover.svg")),
    ("art/mist.svg", sample!("zine/art/mist.svg")),
    ("art/night.svg", sample!("zine/art/night.svg")),
    ("art/rain.svg", sample!("zine/art/rain.svg")),
    ("art/wind.svg", sample!("zine/art/wind.svg")),
];
