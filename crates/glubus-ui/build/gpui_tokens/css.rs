//! A small CSS reader: the blocks of a sheet, and the declaration of a selector.

/// A sheet's blocks, headers and declarations.
struct Block {
    header: String,
    decls: Vec<(String, String)>,
    children: Vec<Block>,
}

fn parse(css: &str) -> Vec<Block> {
    let css = strip_comments(css);
    let mut at = 0;
    parse_list(&css, &mut at)
}

/// Reads `header { body }` blocks at one level; a body holds declarations up
/// to its first nested block (an `@media` around rules, a `:root` in one).
fn parse_list(css: &str, at: &mut usize) -> Vec<Block> {
    let bytes = css.as_bytes();
    let mut blocks = Vec::new();
    loop {
        while *at < bytes.len() && bytes[*at].is_ascii_whitespace() {
            *at += 1;
        }
        if *at >= bytes.len() {
            return blocks;
        }
        if bytes[*at] == b'}' {
            *at += 1;
            return blocks;
        }
        let header_start = *at;
        while *at < bytes.len() && bytes[*at] != b'{' && bytes[*at] != b'}' {
            *at += 1;
        }
        if *at >= bytes.len() || bytes[*at] == b'}' {
            if *at < bytes.len() {
                *at += 1;
            }
            return blocks;
        }
        let header = css[header_start..*at].trim().to_owned();
        *at += 1;
        // The body: declarations, then either nested blocks or the closing
        // brace of the whole style sheet.
        let body_start = *at;
        let mut scan = *at;
        while scan < bytes.len() && bytes[scan] != b'{' && bytes[scan] != b'}' {
            scan += 1;
        }
        let (decls, children) = if scan < bytes.len() && bytes[scan] == b'{' {
            // The nested block's header starts after the last statement of
            // this body: its declarations end there, not at the brace.
            let mut header_start = body_start;
            let mut back = scan;
            while back > body_start {
                back -= 1;
                if bytes[back] == b';' || bytes[back] == b'}' {
                    header_start = back + 1;
                    break;
                }
            }
            let decls = declarations(css[body_start..header_start].trim());
            *at = header_start;
            (decls, parse_list(css, at))
        } else {
            let decls = declarations(css[body_start..scan].trim());
            *at = scan;
            if *at < bytes.len() {
                *at += 1;
            }
            (decls, Vec::new())
        };
        blocks.push(Block { header, decls, children });
    }
}

fn declarations(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|line| {
            let (property, value) = line.split_once(':')?;
            let property = property.trim().to_owned();
            (!property.is_empty()).then(|| (property, value.trim().to_owned()))
        })
        .collect()
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The declarations of the first top-level block whose header is `selector`.
pub(super) fn top_level(css: &str, selector: &str) -> Option<Vec<(String, String)>> {
    let blocks = parse(css);
    blocks.into_iter().find(|block| block.header == selector).map(|block| block.decls)
}

/// The value of `property` in the first block `selector` (at any depth) that
/// declares it.
pub(super) fn find_decl(css: &str, selector: &str, property: &str) -> Option<String> {
    let blocks = parse(css);
    find_in(&blocks, selector, property)
}

/// Whether a block's header names `selector`; both are comma lists.
fn heads(block: &Block, selector: &str) -> bool {
    let named = |list: &str, wanted: &str| list.split(',').any(|part| part.trim() == wanted);
    selector.split(',').any(|wanted| named(&block.header, wanted.trim()))
}

fn find_in(blocks: &[Block], selector: &str, property: &str) -> Option<String> {
    for block in blocks {
        if heads(block, selector)
            && let Some((_, value)) = block.decls.iter().find(|(name, _)| name == property)
        {
            return Some(value.clone());
        }
    }
    for block in blocks {
        if let Some(found) = find_in(&block.children, selector, property) {
            return Some(found);
        }
    }
    None
}
