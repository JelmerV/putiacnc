//! The built-in posts: GRBL, grblHAL, FluidNC, Mach3 / LinuxCNC and Marlin, as post packages embedded in the binary
//! (`builtin/<name>/post.toml`) and run by the same engine as any package. A machine names one with `"post": "builtin:<name>"`
//! (`post::for_machine` picks it).
use super::Package;
use std::sync::OnceLock;

/// The built-in posts (`Machine.post` = `"builtin:<key>"`; before phase 4a the dialect names of `model::DIALECTS`). grblHAL and
/// FluidNC write what GRBL gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect { Grbl, GrblHal, FluidNc, Mach, Marlin }

impl Dialect {
    pub const ALL: [Dialect; 5] = [Dialect::Grbl, Dialect::GrblHal, Dialect::FluidNc, Dialect::Mach, Dialect::Marlin];

    /// The dialect of an old dialect name ("", "mach", ...) or a post reference ("builtin:mach"); anything unknown is GRBL (as old
    /// files always read). For a machine's post use `post::for_machine`, which refuses an unknown built-in.
    pub fn from_post(post: &str) -> Dialect {
        match post.strip_prefix("builtin:").unwrap_or(post) { "grblhal" => Dialect::GrblHal, "fluidnc" => Dialect::FluidNc, "mach" => Dialect::Mach, "marlin" => Dialect::Marlin, _ => Dialect::Grbl }
    }
    /// The built-in with this folder name (`key`), exactly.
    pub fn from_key(key: &str) -> Option<Dialect> { Dialect::ALL.into_iter().find(|d| d.key() == key) }
    /// How a machine names this post: `"builtin:<key>"`.
    pub fn post_ref(self) -> String { format!("builtin:{}", self.key()) }
    /// The package's folder name under `src/post/builtin/`.
    pub fn key(self) -> &'static str {
        match self { Dialect::Grbl => "grbl", Dialect::GrblHal => "grblhal", Dialect::FluidNc => "fluidnc", Dialect::Mach => "mach", Dialect::Marlin => "marlin" }
    }
    /// The package's manifest.
    pub fn source(self) -> &'static str {
        match self {
            Dialect::Grbl => include_str!("builtin/grbl/post.toml"),
            Dialect::GrblHal => include_str!("builtin/grblhal/post.toml"),
            Dialect::FluidNc => include_str!("builtin/fluidnc/post.toml"),
            Dialect::Mach => include_str!("builtin/mach/post.toml"),
            Dialect::Marlin => include_str!("builtin/marlin/post.toml"),
        }
    }
}

/// The built-in post of a dialect, loaded once.
pub fn builtin(d: Dialect) -> &'static Package {
    static POSTS: OnceLock<Vec<Package>> = OnceLock::new();
    let posts = POSTS.get_or_init(|| Dialect::ALL.iter().map(|d| {
        // a built-in that does not load is a bug in this build; the lint test catches it before a release
        let mut p = Package::load(&format!("builtin:{}/post.toml", d.key()), d.source()).unwrap_or_else(|e| panic!("built-in post: {e}"));
        p.builtin = true;
        p
    }).collect());
    &posts[d as usize]
}

/// The post reference of an old dialect name ("" → "builtin:grbl", "mach" → "builtin:mach"; anything unknown is GRBL).
pub fn builtin_ref(dialect: &str) -> String { Dialect::from_post(dialect).post_ref() }
