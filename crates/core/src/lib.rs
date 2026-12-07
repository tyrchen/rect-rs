//! Core pure-Rust library for `rect-rs`:
//! layout IR, parsers (columns, center, JSON spec, 2D DSL), two-pass layout solver,
//! configuration with profiles/presets/aliases, window matcher, undo history, and orchestration
//! engine.

pub mod config;
pub mod engine;
pub mod error;
pub mod history;
pub mod layout;
pub mod matcher;
pub mod model;
pub mod platform;

/// Crate version taken from `Cargo.toml` at compile time.
///
/// # Examples
///
/// ```
/// assert!(!rect_rs_core::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn test_should_expose_package_version() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
