//! Application & window matching with alias resolution, tiered fuzzy matching,
//! Z-order disambiguation, title regex filtering, and cross-slot deduplication.

use std::collections::{BTreeMap, HashSet};

use regex::RegexBuilder;

use crate::{
    error::{RectError, Result},
    layout::ir::WindowSelector,
    model::WindowInfo,
};

/// Maximum compiled regex size to prevent ReDoS / memory exhaustion from untrusted patterns.
const REGEX_SIZE_LIMIT: usize = 256 * 1024;

/// Maximum regex pattern length in bytes.
const MAX_REGEX_BYTES: usize = 256;

/// Result of attempting to match a [`WindowSelector`] against discovered windows.
#[derive(Debug, Clone)]
pub enum MatchOutcome {
    /// Successfully matched a specific window.
    Matched(WindowInfo),
    /// No window matched; includes a human-readable diagnostic reason.
    Missing {
        /// Original selector text.
        selector: String,
        /// Explanation of why no window matched.
        reason: String,
    },
}

/// Stateful matcher that prevents duplicate slots in the same layout from grabbing the same window.
#[derive(Debug)]
pub struct WindowMatcher<'a> {
    aliases: &'a BTreeMap<String, Vec<String>>,
    windows: &'a [WindowInfo],
    assigned_ids: HashSet<u32>,
}

impl<'a> WindowMatcher<'a> {
    /// Create a matcher over a snapshot of discovered windows and effective alias table.
    #[must_use]
    pub fn new(aliases: &'a BTreeMap<String, Vec<String>>, windows: &'a [WindowInfo]) -> Self {
        Self {
            aliases,
            windows,
            assigned_ids: HashSet::new(),
        }
    }

    /// Resolve a [`WindowSelector`] to a window, reserving its `window_id` so subsequent slots
    /// referencing the same app automatically advance to the next Z-order window.
    pub fn match_selector(&mut self, selector: &WindowSelector) -> Result<MatchOutcome> {
        if let Some(target_id) = selector.window_id {
            if let Some(win) = self.windows.iter().find(|w| w.window_id == target_id) {
                if !self.assigned_ids.insert(win.window_id) {
                    return Ok(MatchOutcome::Missing {
                        selector: selector.raw.clone(),
                        reason: format!(
                            "window id:{target_id} is already assigned to another slot"
                        ),
                    });
                }
                return Ok(MatchOutcome::Matched(win.clone()));
            }
            return Ok(MatchOutcome::Missing {
                selector: selector.raw.clone(),
                reason: format!("window id:{target_id} not found on current Space"),
            });
        }

        let app_query = selector.app.as_deref().ok_or_else(|| {
            RectError::InvalidSpec(format!(
                "selector `{}` has neither app nor window id",
                selector.raw
            ))
        })?;

        let mut candidates = self.find_app_candidates(app_query);
        if candidates.is_empty() {
            return Ok(MatchOutcome::Missing {
                selector: selector.raw.clone(),
                reason: format!(
                    "no window matching `{app_query}` found on current Space (app may not be \
                     running or its windows are on another Space)"
                ),
            });
        }

        // Apply optional `[title~="..."]` regex filter.
        if let Some(ref pattern) = selector.title_regex {
            if pattern.len() > MAX_REGEX_BYTES {
                return Err(RectError::InvalidRegex {
                    pattern: pattern.clone(),
                    message: format!("pattern exceeds {MAX_REGEX_BYTES} bytes"),
                });
            }
            let re = RegexBuilder::new(pattern)
                .size_limit(REGEX_SIZE_LIMIT)
                .dfa_size_limit(REGEX_SIZE_LIMIT)
                .build()
                .map_err(|err| RectError::InvalidRegex {
                    pattern: pattern.clone(),
                    message: err.to_string(),
                })?;

            candidates.retain(|w| re.is_match(&w.title));
            if candidates.is_empty() {
                return Ok(MatchOutcome::Missing {
                    selector: selector.raw.clone(),
                    reason: format!(
                        "application `{app_query}` is running, but no window title matched \
                         /{pattern}/"
                    ),
                });
            }
        }

        // Sort candidates: non-minimized first, then Z-order ascending (frontmost first),
        // then window_id for deterministic tie-breaking.
        candidates.sort_by_key(|w| (w.minimized, w.z_index, w.window_id));

        if let Some(one_based_index) = selector.index {
            let zero_idx = one_based_index.saturating_sub(1);
            if let Some(&win) = candidates.get(zero_idx) {
                if !self.assigned_ids.insert(win.window_id) {
                    return Ok(MatchOutcome::Missing {
                        selector: selector.raw.clone(),
                        reason: format!(
                            "matched window #{} (id:{}) is already assigned to another slot",
                            one_based_index, win.window_id
                        ),
                    });
                }
                return Ok(MatchOutcome::Matched(win.clone()));
            }
            return Ok(MatchOutcome::Missing {
                selector: selector.raw.clone(),
                reason: format!(
                    "requested window #{one_based_index} of `{app_query}`, but only {} matching \
                     window(s) exist",
                    candidates.len()
                ),
            });
        }

        // Default: pick the frontmost matching window not already assigned to an earlier slot.
        if let Some(&win) = candidates
            .iter()
            .find(|w| !self.assigned_ids.contains(&w.window_id))
        {
            self.assigned_ids.insert(win.window_id);
            Ok(MatchOutcome::Matched(win.clone()))
        } else {
            Ok(MatchOutcome::Missing {
                selector: selector.raw.clone(),
                reason: format!(
                    "all {} matching window(s) for `{app_query}` are already assigned to other \
                     slots",
                    candidates.len()
                ),
            })
        }
    }

    /// Tiered application matching:
    /// 0. Alias expansion (exact bundle ID or exact app name, case-insensitive)
    /// 1. Exact bundle ID (case-insensitive)
    /// 2. Exact app name (case-insensitive)
    /// 3. Prefix match on app name or bundle ID trailing segment
    /// 4. Substring match on app name or bundle ID
    fn find_app_candidates(&self, query: &str) -> Vec<&'a WindowInfo> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }

        // Tier 0: alias targets
        if let Some(targets) = self.aliases.get(&q) {
            let lowered_targets: Vec<String> = targets
                .iter()
                .map(|t| t.trim().to_ascii_lowercase())
                .collect();
            let tier0: Vec<&WindowInfo> = self
                .windows
                .iter()
                .filter(|w| {
                    let app_l = w.app_name.to_ascii_lowercase();
                    let bid_l = w
                        .bundle_id
                        .as_deref()
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    lowered_targets
                        .iter()
                        .any(|t| !t.is_empty() && (app_l == *t || bid_l == *t))
                })
                .collect();
            if !tier0.is_empty() {
                return tier0;
            }
        }

        // Tier 1: exact bundle ID
        let tier1: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| {
                w.bundle_id
                    .as_deref()
                    .is_some_and(|b| b.eq_ignore_ascii_case(&q))
            })
            .collect();
        if !tier1.is_empty() {
            return tier1;
        }

        // Tier 2: exact app name
        let tier2: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| w.app_name.eq_ignore_ascii_case(&q))
            .collect();
        if !tier2.is_empty() {
            return tier2;
        }

        // Tier 3: prefix match on app name or last bundle segment
        let tier3: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| {
                let app_l = w.app_name.to_ascii_lowercase();
                if app_l.starts_with(&q) {
                    return true;
                }
                if let Some(ref bid) = w.bundle_id
                    && let Some(last_seg) = bid.rsplit('.').next()
                    && last_seg.to_ascii_lowercase().starts_with(&q)
                {
                    return true;
                }
                false
            })
            .collect();
        if !tier3.is_empty() {
            return tier3;
        }

        // Tier 4: substring match on app name or bundle ID
        self.windows
            .iter()
            .filter(|w| {
                w.app_name.to_ascii_lowercase().contains(&q)
                    || w.bundle_id
                        .as_deref()
                        .is_some_and(|b| b.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }
}

/// Resolve launch identifiers (bundle IDs / app names) to try when `on_missing = launch`.
#[must_use]
pub fn launch_candidates(aliases: &BTreeMap<String, Vec<String>>, query: &str) -> Vec<String> {
    let q = query.trim().to_ascii_lowercase();
    if let Some(targets) = aliases.get(&q)
        && !targets.is_empty()
    {
        return targets.clone();
    }
    vec![query.trim().to_owned()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, layout::parser::parse_window_selector, model::Rect};

    fn sample_window(
        id: u32,
        app: &str,
        bundle: &str,
        title: &str,
        z: usize,
        minimized: bool,
    ) -> WindowInfo {
        WindowInfo {
            window_id: id,
            app_name: app.to_owned(),
            bundle_id: Some(bundle.to_owned()),
            pid: id as i32,
            title: title.to_owned(),
            screen_index: 1,
            frame: Rect::new(0.0, 25.0, 800.0, 600.0),
            z_index: z,
            minimized,
            hidden: false,
            focused: z == 0,
            subrole: Some("AXStandardWindow".to_owned()),
        }
    }

    #[test]
    fn test_should_deduplicate_repeated_app_selectors_by_z_order() {
        let aliases = Config::builtin_aliases();
        let windows = vec![
            sample_window(10, "Google Chrome", "com.google.Chrome", "Docs", 2, false),
            sample_window(11, "Google Chrome", "com.google.Chrome", "GitHub", 0, false),
            sample_window(20, "Ghostty", "com.mitchellh.ghostty", "zsh", 1, false),
        ];

        let mut matcher = WindowMatcher::new(&aliases, &windows);
        let first = matcher
            .match_selector(&parse_window_selector("chrome").unwrap())
            .unwrap();
        let second = matcher
            .match_selector(&parse_window_selector("chrome").unwrap())
            .unwrap();

        match (first, second) {
            (MatchOutcome::Matched(w1), MatchOutcome::Matched(w2)) => {
                assert_eq!(w1.window_id, 11);
                assert_eq!(w2.window_id, 10);
            }
            other => panic!("expected two distinct Chrome windows, got {other:?}"),
        }
    }

    #[test]
    fn test_should_filter_by_title_regex_and_index_and_id() {
        let aliases = Config::builtin_aliases();
        let windows = vec![
            sample_window(
                10,
                "Google Chrome",
                "com.google.Chrome",
                "Docs - Rust",
                0,
                false,
            ),
            sample_window(
                11,
                "Google Chrome",
                "com.google.Chrome",
                "GitHub - PR #42",
                1,
                false,
            ),
            sample_window(
                12,
                "Google Chrome",
                "com.google.Chrome",
                "GitHub - Issues",
                2,
                false,
            ),
        ];

        let mut matcher = WindowMatcher::new(&aliases, &windows);
        let m1 = matcher
            .match_selector(&parse_window_selector(r#"chrome[title~="GitHub"]#2"#).unwrap())
            .unwrap();
        assert!(matches!(m1, MatchOutcome::Matched(w) if w.window_id == 12));

        let m2 = matcher
            .match_selector(&parse_window_selector("id:10").unwrap())
            .unwrap();
        assert!(matches!(m2, MatchOutcome::Matched(w) if w.window_id == 10));
    }
}
