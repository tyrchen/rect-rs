//! Declarative tree-based Layout IR and serde specs for JSON and TOML layouts.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{
    error::{RectError, Result},
    model::{OnMissing, ScreenSelector},
};

/// Maximum allowed nesting depth for layout trees to guard against pathological input.
pub const MAX_LAYOUT_DEPTH: usize = 16;

/// Maximum allowed leaf/child elements in a single split container.
pub const MAX_SPLIT_CHILDREN: usize = 64;

/// Maximum byte length for a raw window selector expression.
pub const MAX_SELECTOR_BYTES: usize = 256;

/// Axis along which a [`LayoutNode::Split`] divides available space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Arrange children horizontally from left to right.
    #[serde(alias = "horizontal", alias = "h")]
    Row,
    /// Arrange children vertically from top to bottom.
    #[serde(alias = "vertical", alias = "v")]
    Col,
}

/// Sizing specification for a child within a [`LayoutNode::Split`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SizeSpec {
    /// Percentage of the container's usable axis length (`0.0 < p <= 100.0`).
    Percent(f64),
    /// Fixed length in logical points (`px > 0.0`).
    FixedPx(f64),
    /// Relative share of remaining space after fixed and percentage items (`w > 0.0`).
    Weight(f64),
    /// Automatic equal share of remaining space (equivalent to `Weight(1.0)`).
    #[default]
    Auto,
}

impl fmt::Display for SizeSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Percent(p) => write!(f, "{p}%"),
            Self::FixedPx(px) => write!(f, "{px}px"),
            Self::Weight(w) => write!(f, "{w}"),
            Self::Auto => f.write_str("auto"),
        }
    }
}

impl FromStr for SizeSpec {
    type Err = RectError;

    fn from_str(raw: &str) -> Result<Self> {
        let s = raw.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("auto") {
            return Ok(Self::Auto);
        }
        if let Some(pct_str) = s.strip_suffix('%') {
            let pct: f64 = pct_str
                .trim()
                .parse()
                .map_err(|_| RectError::InvalidSpec(format!("invalid percentage size `{raw}`")))?;
            if !pct.is_finite() || pct <= 0.0 || pct > 100.0 {
                return Err(RectError::InvalidSpec(format!(
                    "percentage size `{raw}` must be in (0, 100]"
                )));
            }
            return Ok(Self::Percent(pct));
        }
        if let Some(px_str) = s.strip_suffix("px").or_else(|| s.strip_suffix("pt")) {
            let px: f64 = px_str
                .trim()
                .parse()
                .map_err(|_| RectError::InvalidSpec(format!("invalid fixed pixel size `{raw}`")))?;
            if !px.is_finite() || px <= 0.0 {
                return Err(RectError::InvalidSpec(format!(
                    "fixed size `{raw}` must be a positive finite number"
                )));
            }
            return Ok(Self::FixedPx(px));
        }
        let weight: f64 = s.parse().map_err(|_| {
            RectError::InvalidSpec(format!(
                "invalid size `{raw}`; expected `<N>%`, `<N>px`, positive weight, or `auto`"
            ))
        })?;
        if !weight.is_finite() || weight <= 0.0 {
            return Err(RectError::InvalidSpec(format!(
                "weight `{raw}` must be a positive finite number"
            )));
        }
        Ok(Self::Weight(weight))
    }
}

impl Serialize for SizeSpec {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SizeSpec {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::from_str(&raw).map_err(serde::de::Error::custom)
    }
}

/// Selector identifying a target window by app/alias, Z-order index, title regex, or `CGWindowID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSelector {
    /// Original user-provided selector string (without trailing size spec).
    pub raw: String,
    /// Application alias, bundle ID, or name query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Exact `CGWindowID` (`id:<window_id>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_id: Option<u32>,
    /// Optional 1-based Z-order window index (`#<n>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Optional title regex filter (`[title~="<pattern>"]`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_regex: Option<String>,
}

impl WindowSelector {
    /// Build a simple selector matching an application name or alias.
    #[must_use]
    pub fn app(name: impl Into<String>) -> Self {
        let s = name.into();
        Self {
            raw: s.clone(),
            app: Some(s),
            window_id: None,
            index: None,
            title_regex: None,
        }
    }

    /// Build a selector targeting a specific `CGWindowID`.
    #[must_use]
    pub fn by_window_id(id: u32) -> Self {
        Self {
            raw: format!("id:{id}"),
            app: None,
            window_id: Some(id),
            index: None,
            title_regex: None,
        }
    }
}

/// A child entry in a [`LayoutNode::Split`], pairing a [`SizeSpec`] with a subtree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutChild {
    /// Requested size along the parent split axis.
    pub size: SizeSpec,
    /// Child layout node.
    pub node: LayoutNode,
}

impl LayoutChild {
    /// Construct a new [`LayoutChild`].
    #[must_use]
    pub const fn new(size: SizeSpec, node: LayoutNode) -> Self {
        Self { size, node }
    }
}

/// Recursive tree representing an arbitrary 1D or 2D window layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LayoutNode {
    /// Split container distributing space among ordered children along [`Direction`].
    Split {
        /// Split orientation (`row` or `col`).
        direction: Direction,
        /// Optional gap override in points; inherits active layout gap when `None`.
        #[serde(skip_serializing_if = "Option::is_none")]
        gap: Option<f64>,
        /// Child subtrees.
        children: Vec<LayoutChild>,
    },
    /// Leaf slot bound to a window selector.
    Window(WindowSelector),
    /// Empty whitespace placeholder (`_`).
    Empty,
}

impl LayoutNode {
    /// Collect all window selectors in deterministic depth-first traversal order.
    pub fn collect_selectors(&self, out: &mut Vec<WindowSelector>) {
        match self {
            Self::Split { children, .. } => {
                for child in children {
                    child.node.collect_selectors(out);
                }
            }
            Self::Window(sel) => out.push(sel.clone()),
            Self::Empty => {}
        }
    }

    /// Validate tree depth and child counts.
    pub fn validate(&self) -> Result<()> {
        self.validate_at_depth(0)
    }

    fn validate_at_depth(&self, depth: usize) -> Result<()> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(RectError::InvalidLayout(format!(
                "layout tree exceeds maximum nesting depth of {MAX_LAYOUT_DEPTH}"
            )));
        }
        if let Self::Split { gap, children, .. } = self {
            if children.is_empty() {
                return Err(RectError::InvalidLayout(
                    "split node must contain at least one child".to_owned(),
                ));
            }
            if children.len() > MAX_SPLIT_CHILDREN {
                return Err(RectError::InvalidLayout(format!(
                    "split node exceeds maximum child count of {MAX_SPLIT_CHILDREN}"
                )));
            }
            if let Some(g) = gap
                && (!g.is_finite() || *g < 0.0)
            {
                return Err(RectError::InvalidLayout(format!(
                    "split gap must be finite and >= 0, got {g}"
                )));
            }
            for child in children {
                child.node.validate_at_depth(depth + 1)?;
            }
        }
        Ok(())
    }
}

/// Serde representation for a layout node in JSON (`apply --spec`) or TOML (`[presets.*.layout]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LayoutNodeSpec {
    /// Split node with `direction` and `children`.
    Split {
        /// Split orientation (`row` or `col`).
        direction: Direction,
        /// Optional size relative to parent container.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<SizeSpec>,
        /// Optional gap override between direct children.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<f64>,
        /// Nested child specs.
        children: Vec<LayoutNodeSpec>,
    },
    /// Leaf window node with `app` selector string (supports `chrome#2`, `chrome[title~="..."]`,
    /// `id:123`, or `_`).
    Window {
        /// Selector string (or `_` for an empty placeholder).
        app: String,
        /// Optional size relative to parent container.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<SizeSpec>,
    },
    /// Explicit empty placeholder node.
    Empty {
        /// Must be `true` to indicate an empty placeholder.
        empty: bool,
        /// Optional size relative to parent container.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<SizeSpec>,
    },
}

/// Per-screen layout block for multi-screen specs and presets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenLayoutSpec {
    /// Target screen selector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenSelector>,
    /// Optional profile name override for this screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Optional gap override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Optional padding override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    /// Optional `on_missing` policy override.
    #[serde(default, alias = "onMissing", skip_serializing_if = "Option::is_none")]
    pub on_missing: Option<OnMissing>,
    /// Optional raise-windows override.
    #[serde(
        default,
        alias = "raiseWindows",
        skip_serializing_if = "Option::is_none"
    )]
    pub raise_windows: Option<bool>,
    /// Optional launch timeout override in milliseconds.
    #[serde(
        default,
        alias = "launchTimeoutMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_timeout_ms: Option<u64>,
    /// Horizontal columns shorthand (`["chrome", "ghostty:50%", "safari"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    /// Compact 2D DSL expression (`"ghostty:60% | (chrome / safari)"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsl: Option<String>,
    /// Structured 2D layout tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutNodeSpec>,
}

/// Top-level declarative layout document accepted by `rect-rs apply --spec`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDocument {
    /// Target screen selector for single-screen specs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenSelector>,
    /// Optional profile name to inherit settings from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Optional gap in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Optional outer screen padding in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    /// Optional `on_missing` policy override.
    #[serde(default, alias = "onMissing", skip_serializing_if = "Option::is_none")]
    pub on_missing: Option<OnMissing>,
    /// Optional raise-windows override.
    #[serde(
        default,
        alias = "raiseWindows",
        skip_serializing_if = "Option::is_none"
    )]
    pub raise_windows: Option<bool>,
    /// Optional launch timeout override in milliseconds.
    #[serde(
        default,
        alias = "launchTimeoutMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_timeout_ms: Option<u64>,
    /// Single-screen horizontal columns shorthand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    /// Single-screen compact 2D DSL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsl: Option<String>,
    /// Single-screen structured 2D layout tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutNodeSpec>,
    /// Multi-screen layout definitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screens: Option<Vec<ScreenLayoutSpec>>,
}
