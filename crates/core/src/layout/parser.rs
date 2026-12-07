//! Parsers translating CLI `tile`/`center` items, JSON/TOML specs, and compact 2D DSL into
//! [`LayoutNode`] IR.

use std::str::FromStr;

use crate::{
    error::{RectError, Result},
    layout::ir::{
        Direction, LayoutChild, LayoutNode, LayoutNodeSpec, MAX_LAYOUT_DEPTH, MAX_SELECTOR_BYTES,
        SizeSpec, WindowSelector,
    },
};

/// Parse a horizontal list of tile items (e.g., `["chrome", "ghostty:50%", "safari"]`)
/// into a root [`LayoutNode::Split`] with [`Direction::Row`].
pub fn parse_columns(items: &[String]) -> Result<LayoutNode> {
    if items.is_empty() {
        return Err(RectError::InvalidSpec(
            "layout must specify at least one window or `_` placeholder".to_owned(),
        ));
    }

    let mut children = Vec::with_capacity(items.len());
    for item in items {
        children.push(parse_item_with_size(item)?);
    }

    let root = LayoutNode::Split {
        direction: Direction::Row,
        gap: None,
        children,
    };
    root.validate()?;
    Ok(root)
}

/// Compile `rect-rs center <app> <size> --sides <sides...>` into the unified [`LayoutNode`] IR.
pub fn parse_center(app: &str, size_raw: &str, sides: &[String]) -> Result<LayoutNode> {
    let center_size = SizeSpec::from_str(size_raw)?;
    let center_node = parse_leaf_node(app)?;

    let mut children = Vec::new();
    if sides.is_empty() {
        children.push(LayoutChild::new(SizeSpec::Auto, LayoutNode::Empty));
        children.push(LayoutChild::new(center_size, center_node));
        children.push(LayoutChild::new(SizeSpec::Auto, LayoutNode::Empty));
    } else if sides.len() == 1 {
        let side = sides
            .first()
            .ok_or_else(|| RectError::InvalidSpec("missing side application".to_owned()))?;
        children.push(parse_item_with_size(side)?);
        children.push(LayoutChild::new(center_size, center_node));
        children.push(LayoutChild::new(SizeSpec::Auto, LayoutNode::Empty));
    } else {
        let mid = sides.len().div_ceil(2);
        for left in &sides[..mid] {
            children.push(parse_item_with_size(left)?);
        }
        children.push(LayoutChild::new(center_size, center_node));
        for right in &sides[mid..] {
            children.push(parse_item_with_size(right)?);
        }
    }

    let root = LayoutNode::Split {
        direction: Direction::Row,
        gap: None,
        children,
    };
    root.validate()?;
    Ok(root)
}

/// Convert a deserialized [`LayoutNodeSpec`] (JSON or TOML) into a validated [`LayoutNode`] IR.
pub fn compile_node_spec(spec: &LayoutNodeSpec) -> Result<LayoutNode> {
    let child = compile_child_spec(spec, 0)?;
    child.node.validate()?;
    Ok(child.node)
}

fn compile_child_spec(spec: &LayoutNodeSpec, depth: usize) -> Result<LayoutChild> {
    if depth > MAX_LAYOUT_DEPTH {
        return Err(RectError::InvalidLayout(format!(
            "layout tree exceeds maximum nesting depth of {MAX_LAYOUT_DEPTH}"
        )));
    }
    match spec {
        LayoutNodeSpec::Split {
            direction,
            size,
            gap,
            children,
        } => {
            if children.is_empty() {
                return Err(RectError::InvalidSpec(
                    "split node in spec must have at least one child".to_owned(),
                ));
            }
            let mut compiled = Vec::with_capacity(children.len());
            for child in children {
                compiled.push(compile_child_spec(child, depth + 1)?);
            }
            Ok(LayoutChild::new(
                size.unwrap_or(SizeSpec::Auto),
                LayoutNode::Split {
                    direction: *direction,
                    gap: *gap,
                    children: compiled,
                },
            ))
        }
        LayoutNodeSpec::Window { app, size } => {
            // Allow either explicit `size` field or inline `app:50%` shorthand when `size` is
            // absent.
            if let Some(explicit_size) = size {
                let node = parse_leaf_node(app)?;
                Ok(LayoutChild::new(*explicit_size, node))
            } else {
                parse_item_with_size(app)
            }
        }
        LayoutNodeSpec::Empty { empty, size } => {
            if !empty {
                return Err(RectError::InvalidSpec(
                    "empty layout node must set `empty: true`".to_owned(),
                ));
            }
            Ok(LayoutChild::new(
                size.unwrap_or(SizeSpec::Auto),
                LayoutNode::Empty,
            ))
        }
    }
}

/// Parse a single item with optional `:SIZE` suffix (e.g., `ghostty:50%`, `chrome#2:1`,
/// `id:4821:40%`, `_:20%`).
pub fn parse_item_with_size(raw: &str) -> Result<LayoutChild> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RectError::InvalidSpec(
            "layout item must not be empty".to_owned(),
        ));
    }
    if trimmed.len() > MAX_SELECTOR_BYTES {
        return Err(RectError::InvalidSpec(format!(
            "layout item exceeds {MAX_SELECTOR_BYTES} bytes"
        )));
    }

    let (selector_part, size) = split_trailing_size(trimmed)?;
    let node = parse_leaf_node(selector_part)?;
    Ok(LayoutChild::new(size, node))
}

/// Parse a leaf node without size suffix (`_` or [`WindowSelector`]).
pub fn parse_leaf_node(raw: &str) -> Result<LayoutNode> {
    let trimmed = raw.trim();
    if trimmed == "_" {
        return Ok(LayoutNode::Empty);
    }
    let selector = parse_window_selector(trimmed)?;
    Ok(LayoutNode::Window(selector))
}

/// Parse a [`WindowSelector`] supporting `app`, `app#n`, `app[title~="regex"]`, and
/// `id:<cg_window_id>`.
pub fn parse_window_selector(raw: &str) -> Result<WindowSelector> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RectError::InvalidSpec(
            "window selector must not be empty".to_owned(),
        ));
    }
    if trimmed.len() > MAX_SELECTOR_BYTES {
        return Err(RectError::InvalidSpec(format!(
            "window selector exceeds {MAX_SELECTOR_BYTES} bytes"
        )));
    }

    if let Some(id_str) = trimmed.strip_prefix("id:") {
        let id: u32 = id_str.trim().parse().map_err(|_| {
            RectError::InvalidSpec(format!("invalid window id selector `{trimmed}`"))
        })?;
        return Ok(WindowSelector::by_window_id(id));
    }

    // Extract optional `[title~="..."]` bracket block (can appear before or after `#n`).
    if let Some(open_idx) = trimmed.find('[') {
        let close_idx = find_matching_bracket(trimmed, open_idx)?;
        let inside = &trimmed[open_idx + 1..close_idx];
        let title_regex = Some(parse_title_filter(inside)?);

        let before = &trimmed[..open_idx];
        let after = &trimmed[close_idx + 1..];
        let combined = format!("{before}{after}");
        let (app_name, index) = parse_app_and_index(&combined)?;
        return Ok(WindowSelector {
            raw: trimmed.to_owned(),
            app: Some(app_name.to_owned()),
            window_id: None,
            index,
            title_regex,
        });
    }

    let (app_name, index) = parse_app_and_index(trimmed)?;

    Ok(WindowSelector {
        raw: trimmed.to_owned(),
        app: Some(app_name.to_owned()),
        window_id: None,
        index,
        title_regex: None,
    })
}

fn parse_app_and_index(input: &str) -> Result<(&str, Option<usize>)> {
    let s = input.trim();
    if let Some((app, idx_str)) = s.rsplit_once('#') {
        let app_trimmed = app.trim();
        if app_trimmed.is_empty() {
            return Err(RectError::InvalidSpec(format!(
                "missing application name before `#{idx_str}`"
            )));
        }
        let idx: usize = idx_str.trim().parse().map_err(|_| {
            RectError::InvalidSpec(format!("invalid window index `#{idx_str}` in `{s}`"))
        })?;
        if idx == 0 {
            return Err(RectError::InvalidSpec(format!(
                "window index `#0` in `{s}` is invalid; indices are 1-based (`#1`, `#2`, ...)"
            )));
        }
        Ok((app_trimmed, Some(idx)))
    } else {
        if s.is_empty() {
            return Err(RectError::InvalidSpec(
                "missing application name in window selector".to_owned(),
            ));
        }
        Ok((s, None))
    }
}

fn find_matching_bracket(s: &str, open_idx: usize) -> Result<usize> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (offset, ch) in s[open_idx + 1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if ch == ']' && !in_quotes {
            return Ok(open_idx + 1 + offset);
        }
    }
    Err(RectError::InvalidSpec(format!(
        "unclosed `[` in selector `{s}`"
    )))
}

fn parse_title_filter(inside: &str) -> Result<String> {
    let trimmed = inside.trim();
    let rhs = trimmed
        .strip_prefix("title~=")
        .or_else(|| trimmed.strip_prefix("title ~="))
        .ok_or_else(|| {
            RectError::InvalidSpec(format!(
                "unsupported bracket filter `[{inside}]`; expected `[title~=\"<regex>\"]`"
            ))
        })?
        .trim();

    if rhs.starts_with('"') && rhs.ends_with('"') && rhs.len() >= 2 {
        let inner = &rhs[1..rhs.len() - 1];
        let mut unescaped = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => unescaped.push('"'),
                    Some('\\') => unescaped.push('\\'),
                    Some(other) => {
                        unescaped.push('\\');
                        unescaped.push(other);
                    }
                    None => unescaped.push('\\'),
                }
            } else {
                unescaped.push(ch);
            }
        }
        if unescaped.is_empty() {
            return Err(RectError::InvalidSpec(
                "title regex filter must not be empty".to_owned(),
            ));
        }
        Ok(unescaped)
    } else if !rhs.is_empty() {
        Ok(rhs.to_owned())
    } else {
        Err(RectError::InvalidSpec(
            "title regex filter must not be empty".to_owned(),
        ))
    }
}

/// Split an optional trailing `:SIZE` outside brackets/quotes, carefully handling `id:4821` and
/// `id:4821:50%`.
fn split_trailing_size(input: &str) -> Result<(&str, SizeSpec)> {
    let mut bracket_depth: usize = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut top_level_colons = Vec::new();

    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes {
            match ch {
                '[' => bracket_depth = bracket_depth.saturating_add(1),
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                ':' if bracket_depth == 0 => top_level_colons.push(idx),
                _ => {}
            }
        }
    }

    if in_quotes || bracket_depth != 0 {
        return Err(RectError::InvalidSpec(format!(
            "unbalanced quotes or brackets in `{input}`"
        )));
    }

    if input.starts_with("id:") {
        // `id:4821` has 1 colon (no size); `id:4821:50%` has 2 colons (second is size).
        if top_level_colons.len() <= 1 {
            return Ok((input, SizeSpec::Auto));
        }
        if let Some(&last_colon) = top_level_colons.last() {
            let sel = &input[..last_colon];
            let size_str = &input[last_colon + 1..];
            let size = SizeSpec::from_str(size_str)?;
            return Ok((sel, size));
        }
    }

    if let Some(&last_colon) = top_level_colons.last() {
        let sel = &input[..last_colon];
        let size_str = &input[last_colon + 1..];
        let size = SizeSpec::from_str(size_str)?;
        return Ok((sel, size));
    }

    Ok((input, SizeSpec::Auto))
}

/// Parse the compact 2D layout DSL into a [`LayoutNode`] tree.
///
/// Grammar:
/// - `row_expr := col_expr ('|' col_expr)*`  (horizontal split)
/// - `col_expr := item ('/' item)*`          (vertical split)
/// - `item     := '(' row_expr ')' (':' size)? | leaf_with_size`
///
/// Examples:
/// - `chrome | ghostty:50% | safari`
/// - `ghostty:60% | (chrome / safari)`
/// - `(chrome | safari):40% / ghostty:60%`
pub fn parse_dsl(input: &str) -> Result<LayoutNode> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(RectError::InvalidSpec(
            "DSL expression must not be empty".to_owned(),
        ));
    }
    if trimmed.len() > 4096 {
        return Err(RectError::InvalidSpec(
            "DSL expression exceeds maximum length of 4096 bytes".to_owned(),
        ));
    }

    let tokens = tokenize_dsl(trimmed)?;
    let mut parser = DslParser {
        tokens: &tokens,
        pos: 0,
    };
    let root = parser.parse_row(0)?;
    if !parser.is_eof() {
        return Err(RectError::InvalidSpec(format!(
            "unexpected token `{}` in DSL expression",
            parser.peek_display()
        )));
    }
    root.node.validate()?;
    Ok(root.node)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DslToken {
    Pipe,
    Slash,
    LParen,
    RParen,
    Atom(String),
}

fn tokenize_dsl(input: &str) -> Result<Vec<DslToken>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket_depth: usize = 0;

    let flush_atom = |buf: &mut String, out: &mut Vec<DslToken>| {
        let t = buf.trim();
        if !t.is_empty() {
            out.push(DslToken::Atom(t.to_owned()));
        }
        buf.clear();
    };

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            current.push(ch);
            continue;
        }
        if in_quotes || bracket_depth > 0 {
            if !in_quotes {
                if ch == '[' {
                    bracket_depth = bracket_depth.saturating_add(1);
                } else if ch == ']' {
                    bracket_depth = bracket_depth.saturating_sub(1);
                }
            }
            current.push(ch);
            continue;
        }

        match ch {
            '[' => {
                bracket_depth = bracket_depth.saturating_add(1);
                current.push(ch);
            }
            '|' => {
                flush_atom(&mut current, &mut tokens);
                tokens.push(DslToken::Pipe);
            }
            '/' => {
                flush_atom(&mut current, &mut tokens);
                tokens.push(DslToken::Slash);
            }
            '(' => {
                flush_atom(&mut current, &mut tokens);
                tokens.push(DslToken::LParen);
            }
            ')' => {
                flush_atom(&mut current, &mut tokens);
                tokens.push(DslToken::RParen);
            }
            _ => current.push(ch),
        }
    }

    if in_quotes || bracket_depth != 0 {
        return Err(RectError::InvalidSpec(format!(
            "unbalanced quotes or brackets in DSL `{input}`"
        )));
    }
    flush_atom(&mut current, &mut tokens);
    Ok(tokens)
}

struct DslParser<'a> {
    tokens: &'a [DslToken],
    pos: usize,
}

impl DslParser<'_> {
    fn is_eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn peek(&self) -> Option<&DslToken> {
        self.tokens.get(self.pos)
    }

    fn peek_display(&self) -> String {
        match self.peek() {
            Some(DslToken::Pipe) => "|".to_owned(),
            Some(DslToken::Slash) => "/".to_owned(),
            Some(DslToken::LParen) => "(".to_owned(),
            Some(DslToken::RParen) => ")".to_owned(),
            Some(DslToken::Atom(s)) => s.clone(),
            None => "<eof>".to_owned(),
        }
    }

    fn parse_row(&mut self, depth: usize) -> Result<LayoutChild> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(RectError::InvalidLayout(format!(
                "DSL exceeds maximum nesting depth of {MAX_LAYOUT_DEPTH}"
            )));
        }
        let first = self.parse_col(depth + 1)?;
        if !matches!(self.peek(), Some(DslToken::Pipe)) {
            return Ok(first);
        }
        let mut children = vec![first];
        while matches!(self.peek(), Some(DslToken::Pipe)) {
            self.pos += 1;
            children.push(self.parse_col(depth + 1)?);
        }
        Ok(LayoutChild::new(
            SizeSpec::Auto,
            LayoutNode::Split {
                direction: Direction::Row,
                gap: None,
                children,
            },
        ))
    }

    fn parse_col(&mut self, depth: usize) -> Result<LayoutChild> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(RectError::InvalidLayout(format!(
                "DSL exceeds maximum nesting depth of {MAX_LAYOUT_DEPTH}"
            )));
        }
        let first = self.parse_primary(depth + 1)?;
        if !matches!(self.peek(), Some(DslToken::Slash)) {
            return Ok(first);
        }
        let mut children = vec![first];
        while matches!(self.peek(), Some(DslToken::Slash)) {
            self.pos += 1;
            children.push(self.parse_primary(depth + 1)?);
        }
        Ok(LayoutChild::new(
            SizeSpec::Auto,
            LayoutNode::Split {
                direction: Direction::Col,
                gap: None,
                children,
            },
        ))
    }

    fn parse_primary(&mut self, depth: usize) -> Result<LayoutChild> {
        match self.peek() {
            Some(DslToken::LParen) => {
                self.pos += 1;
                let mut inner = self.parse_row(depth + 1)?;
                if !matches!(self.peek(), Some(DslToken::RParen)) {
                    return Err(RectError::InvalidSpec(format!(
                        "expected `)` in DSL, found `{}`",
                        self.peek_display()
                    )));
                }
                self.pos += 1;

                // Optional `:SIZE` directly following `)`
                if let Some(DslToken::Atom(suffix)) = self.peek()
                    && let Some(size_str) = suffix.strip_prefix(':')
                {
                    inner.size = SizeSpec::from_str(size_str)?;
                    self.pos += 1;
                }
                Ok(inner)
            }
            Some(DslToken::Atom(text)) => {
                let item = text.clone();
                self.pos += 1;
                parse_item_with_size(&item)
            }
            _ => Err(RectError::InvalidSpec(format!(
                "expected window selector or `(` in DSL, found `{}`",
                self.peek_display()
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ir::LayoutDocument;

    #[test]
    fn test_should_parse_columns_with_sizes_and_empty_slots() {
        let items = vec![
            "_".to_owned(),
            "ghostty:60%".to_owned(),
            "chrome#2:1".to_owned(),
            "id:4821:300px".to_owned(),
        ];
        let ir = parse_columns(&items).unwrap();
        let LayoutNode::Split {
            direction,
            children,
            ..
        } = ir
        else {
            panic!("expected row split");
        };
        assert_eq!(direction, Direction::Row);
        assert_eq!(children.len(), 4);
        assert_eq!(
            children[0],
            LayoutChild::new(SizeSpec::Auto, LayoutNode::Empty)
        );
        assert_eq!(children[1].size, SizeSpec::Percent(60.0));
        assert_eq!(children[2].size, SizeSpec::Weight(1.0));
        assert_eq!(children[3].size, SizeSpec::FixedPx(300.0));
        if let LayoutNode::Window(sel) = &children[3].node {
            assert_eq!(sel.window_id, Some(4821));
        } else {
            panic!("expected window selector");
        }
    }

    #[test]
    fn test_should_parse_title_regex_and_index_selectors() {
        let sel = parse_window_selector(r#"chrome[title~="GitHub | PR"]#2"#).unwrap();
        assert_eq!(sel.app.as_deref(), Some("chrome"));
        assert_eq!(sel.title_regex.as_deref(), Some("GitHub | PR"));
        assert_eq!(sel.index, Some(2));

        let item = parse_item_with_size(r#"chrome[title~="a:b"]:45%"#).unwrap();
        assert_eq!(item.size, SizeSpec::Percent(45.0));
        let LayoutNode::Window(ws) = item.node else {
            panic!("expected window");
        };
        assert_eq!(ws.title_regex.as_deref(), Some("a:b"));
    }

    #[test]
    fn test_should_parse_nested_2d_dsl() {
        let node = parse_dsl("ghostty:60% | (chrome / safari):40%").unwrap();
        let LayoutNode::Split {
            direction,
            children,
            ..
        } = node
        else {
            panic!("expected root row split");
        };
        assert_eq!(direction, Direction::Row);
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].size, SizeSpec::Percent(60.0));
        assert_eq!(children[1].size, SizeSpec::Percent(40.0));
        assert!(matches!(
            children[1].node,
            LayoutNode::Split {
                direction: Direction::Col,
                ..
            }
        ));
    }

    #[test]
    fn test_should_compile_json_spec_document() {
        let json = r#"{
            "screen": "main",
            "gap": 8,
            "layout": {
                "direction": "row",
                "children": [
                    { "app": "ghostty", "size": "60%" },
                    {
                        "direction": "col",
                        "children": [
                            { "app": "chrome" },
                            { "app": "safari" }
                        ]
                    }
                ]
            }
        }"#;
        let doc: LayoutDocument = serde_json::from_str(json).unwrap();
        let layout_spec = doc.layout.as_ref().unwrap();
        let ir = compile_node_spec(layout_spec).unwrap();
        let mut selectors = Vec::new();
        ir.collect_selectors(&mut selectors);
        assert_eq!(selectors.len(), 3);
        assert_eq!(selectors[0].app.as_deref(), Some("ghostty"));
        assert_eq!(selectors[1].app.as_deref(), Some("chrome"));
        assert_eq!(selectors[2].app.as_deref(), Some("safari"));
    }

    #[test]
    fn test_should_reject_invalid_selectors_and_sizes() {
        assert!(parse_window_selector("chrome#0").is_err());
        assert!(parse_item_with_size("chrome:0%").is_err());
        assert!(parse_item_with_size("chrome:105%").is_err());
        assert!(parse_dsl("ghostty | (chrome / safari").is_err());
    }
}
