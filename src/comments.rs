use std::ops::Range;

use crate::source::{SyntaxNode, SyntaxTree, line_of};

pub(crate) struct Comment {
    pub text: String,
    pub line: usize,
    pub bytes: Range<usize>,
}

pub(crate) const COMMENT_KINDS: &[&str] = &["line_comment", "block_comment", "comment", "multiline_comment"];

pub(crate) fn comments(tree: &SyntaxTree) -> Vec<Comment> {
    tree.root()
        .dfs()
        .filter(is_comment)
        .map(|node| Comment {
            text: node.text().to_string(),
            line: line_of(&node),
            bytes: node.range(),
        })
        .collect()
}

fn is_comment(node: &SyntaxNode) -> bool {
    COMMENT_KINDS.contains(&node.kind().as_ref())
        && node
            .parent()
            .is_none_or(|parent| !COMMENT_KINDS.contains(&parent.kind().as_ref()))
}
