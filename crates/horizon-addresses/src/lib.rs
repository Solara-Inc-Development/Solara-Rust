//! Every built-in address of an outside service vanilla doesn't contact, in one place
//! (docs/layers.md#built-in-addresses). `tools/check_addresses.py` keeps new ones from going
//! anywhere else.
//!
//! This is a Horizon-layer crate: the engine and the platform never depend on it. Platform code
//! that talks to a service gets the address passed in from a Horizon crate.

/// Solara-Rust's official survival server (SMP), offered once at the top of the server list by the
/// game and the launcher.
pub const OFFICIAL_SERVER: &str = "rust.solara-inc.in";

/// Earlier official server addresses (empty for Solara-Rust).
pub const OFFICIAL_SERVER_PREVIOUS: &[&str] = &[];

/// Former partner server placeholder (unused in Solara-Rust).
pub const WITHDRAWN_PARTNER_SERVER: &str = "";

/// [`OFFICIAL_SERVER`] with the status port, for askers that don't look SRV up.
pub const OFFICIAL_SERVER_STATUS: &str = "rust.solara-inc.in:24454";

/// Solara-Rust's website, where Solara Launcher is downloaded.
pub const WEBSITE: &str = "https://rust.solara-inc.in";

/// Solara Launcher's download page.
pub const LAUNCHER_DOWNLOAD: &str = "https://rust.solara-inc.in/download";

/// The CurseForge website, where the launcher opens a project's listing.
pub const CURSEFORGE: &str = "https://www.curseforge.com";

/// Modrinth's public v2 API base URL.
pub const MODRINTH_API: &str = "https://api.modrinth.com/v2";

/// Modrinth's website base URL, for project pages and listing validation.
pub const MODRINTH_SITE: &str = "https://modrinth.com";

/// Minecraft's product links, offered by the official build's Mods screen.
pub const MINECRAFT_WEBSITE: &str = "https://minecraft.net";
pub const MINECRAFT_ISSUES: &str = "https://bugs.mojang.com";

/// Microsoft's family settings page, linked when Xbox Live refuses a sign-in as a child account.
pub const MICROSOFT_FAMILY: &str = "https://account.microsoft.com/family";

/// The GitHub repository whose main branch is trusted for prebuilt native-mod base commits.
pub const HORIZON_GITHUB_REPO: &str = "Solara-Inc-Development/Solara-Rust";

/// Solara-Rust's license and issue tracker.
pub const LICENSE: &str = "https://github.com/Solara-Inc-Development/Solara-Rust/blob/main/LICENSE";
pub const ISSUES: &str = "https://github.com/Solara-Inc-Development/Solara-Rust/issues";
/// Solara Launcher's README.
pub const LAUNCHER_README: &str =
    "https://github.com/Solara-Inc-Development/solara-launcher/blob/main/README.md";

/// Legacy GitLab redirect prefix (kept empty so links stay on Solara-Rust).
pub const GITLAB_REPO_PREFIX: &str = "https://rust.solara-inc.in/legacy/-/";

/// This repository on GitHub, with scheme and trailing slash.
pub const GITHUB_REPO_PREFIX: &str = "https://github.com/Solara-Inc-Development/Solara-Rust/";

/// Raw repository files, followed by the commit and source path.
pub const GITHUB_RAW_REPO_PREFIX: &str =
    "https://raw.githubusercontent.com/Solara-Inc-Development/Solara-Rust/";

/// Modpack file hosts, including GitHub's release redirects and the loader's Maven repository.
/// The launcher and porting CLI pass this policy to the platform's checked downloader.
pub const MODPACK_DOWNLOAD_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "gitlab.com",
    "maven.neoforged.net",
];

/// Solara-Rust cosmetics service (`HORIZON_COSMETICS_API` overrides it).
pub const COSMETICS_API: &str = "https://rust.solara-inc.in/api/cosmetics";

/// Solara-Rust telemetry ingest endpoint (`HORIZON_TELEMETRY_URL` overrides it).
pub const TELEMETRY: &str = "https://rust.solara-inc.in/api/telemetry";

/// Solara-Rust performance capture viewer (`HORIZON_PERF_VIEWER` overrides it).
pub const PERF_VIEWER: &str = "https://rust.solara-inc.in/perf";

/// Solara-Rust performance capture upload API (`HORIZON_PERF_CAPTURES` overrides it).
pub const PERF_CAPTURES: &str = "https://rust.solara-inc.in/api/perf/captures";

/// Public STUN servers for Play with Friends' NAT discovery: two independent operators, so one
/// outage doesn't break discovery (`HORIZON_STUN_SERVERS` overrides them).
pub const STUN_SERVERS: &[&str] = &["stun.cloudflare.com:3478", "stun.l.google.com:19302"];

/// Play with Friends' troubleshooting page.
pub const FRIENDS_HELP: &str = "https://rust.solara-inc.in/docs/play-with-friends#troubleshooting";

/// Solara community invite.
pub const COMMUNITY_DISCORD: &str = "https://rust.solara-inc.in/discord";

/// Hosting information page.
pub const HOSTING_PARTNER: &str = "https://rust.solara-inc.in/hosting";

/// Cosmetics shop page.
pub const SHOP: &str = "https://rust.solara-inc.in/shop";

/// Solara-Rust product home.
pub const LAUNCHER_ABOUT: &str = "https://rust.solara-inc.in";

/// Cargo's canonical source identity for the crates.io registry.
pub const CARGO_CRATES_IO_SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Where Solara-Rust's signed lists and pinned artifacts are fetched from.
pub const DIST_BASES: &[&str] = &["https://rust.solara-inc.in/dist/{tag}/{file}"];

/// Mixins source archive override endpoint routed through Solara-Rust.
pub const HORIZON_MIXINS_SOURCE: &str = "https://rust.solara-inc.in/mixins/tar.gz";

/// Mod SDK downloads (`HORIZON_SDK_BASE` overrides it).
pub const SDK_RELEASES: &str = "https://rust.solara-inc.in/sdk/download";
