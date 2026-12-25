//! The items of generated Rust, inside of modules too, with the names that
//! each defines and refers to.

use super::tokens::{Kind, Token, Tokens};
use std::ops::Range;

pub(super) enum Role<'a> {
    /// Kept: `main`, imports, macro calls, foreign blocks.
    Root,
    /// Compiled only for tests of the runtime itself.
    Test,
    /// Kept when a kept item refers to one of the names. A trait can be
    /// used through its methods alone, so their names count as well.
    Definition { names: Vec<&'a str>, layout: bool },
    /// Kept with the types and traits that its header names, each with the
    /// first name of its path.
    Impl { header: Vec<(&'a str, &'a str)> },
}

pub(super) struct Item<'a> {
    pub role: Role<'a>,
    /// The impl that a type's own function belongs to. It comes before its
    /// functions, and they stay only with it.
    pub parent: Option<usize>,
    pub range: Range<usize>,
    /// The tokens whose names the item mentions.
    pub mentions: Range<usize>,
}

pub(super) struct Items<'a> {
    pub items: Vec<Item<'a>>,
    pub modules: Vec<&'a str>,
}

/// Splits the source: O(tokens), as modules are the only nesting.
pub(super) fn split<'a>(source: &'a str, read: &Tokens) -> Items<'a> {
    let mut reader = Reader {
        source,
        tokens: &read.tokens,
        comments: &read.comments,
        found: Items {
            items: Vec::new(),
            modules: Vec::new(),
        },
        parent: None,
    };
    reader.items(0, read.tokens.len());
    reader.found
}

struct Reader<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    comments: &'t [Range<usize>],
    found: Items<'a>,
    parent: Option<usize>,
}

impl<'a> Reader<'a, '_> {
    fn text(&self, at: usize) -> &'a str {
        self.tokens
            .get(at)
            .map_or("", |token| &self.source[token.range.clone()])
    }

    fn name(&self, at: usize) -> Option<&'a str> {
        (self.tokens.get(at)?.kind == Kind::Name).then(|| self.text(at))
    }

    /// The position after the bracket that closes the one here.
    fn group(&self, start: usize) -> usize {
        let mut depth = 0;
        for (at, token) in self.tokens.iter().enumerate().skip(start) {
            match token.kind {
                Kind::Mark(b'(' | b'[' | b'{') => depth += 1,
                Kind::Mark(b')' | b']' | b'}') => {
                    depth -= 1;
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
        }
        panic!(
            "generated Rust has an unclosed bracket: {}",
            self.text(start)
        );
    }

    /// The position after an item that ends with a semicolon, or, for one
    /// with a body, after its braces.
    fn end(&self, mut at: usize, body: bool) -> usize {
        loop {
            let token = self.tokens.get(at);
            match token.map(|token| token.kind) {
                Some(Kind::Mark(b';')) => return at + 1,
                Some(Kind::Mark(b'{')) if body => return self.group(at),
                Some(Kind::Mark(b'(' | b'[' | b'{')) => at = self.group(at),
                Some(_) => at += 1,
                None => panic!("generated Rust ends inside of an item"),
            }
        }
    }

    fn items(&mut self, mut at: usize, end: usize) {
        while at < end {
            at = self.item(at);
        }
    }

    fn item(&mut self, start: usize) -> usize {
        let mut at = start;
        let (mut pinned, mut test) = (false, false);
        while self.text(at) == "#" {
            let inner = self.text(at + 1) == "!";
            let open = at + 1 + usize::from(inner);
            let next = self.group(open);
            if inner {
                self.push(Role::Root, at..next, next);
                return next;
            }
            let words: Vec<_> = (open + 1..next - 1).map(|at| self.text(at)).collect();
            test |= words == ["cfg", "(", "test", ")"];
            pinned |= words
                .iter()
                .any(|word| matches!(*word, "no_mangle" | "export_name" | "used"))
                || words == ["global_allocator"];
            at = next;
        }
        if self.text(at) == "pub" {
            at += 1;
            if self.text(at) == "(" {
                at = self.group(at);
            }
        }
        // `const fn`, `unsafe impl` and `extern "C" fn` begin like others.
        while matches!(self.text(at), "async" | "unsafe")
            || (self.text(at) == "const" && matches!(self.text(at + 1), "fn" | "unsafe" | "async"))
        {
            at += 1;
        }
        if self.text(at) == "extern" && self.text(at + 2) == "fn" {
            at += 2;
        }
        let keyword = self.text(at);
        let named = at + 1 + usize::from(keyword == "static" && self.text(at + 1) == "mut");
        let (role, next) = match keyword {
            "fn" | "struct" | "enum" | "union" | "trait" | "type" | "const" | "static" => {
                let next = self.end(at, !matches!(keyword, "type" | "const" | "static"));
                let mut names = vec![self.text(named)];
                if keyword == "trait" {
                    self.members(named, next, &mut names);
                }
                let role = if names[0] == "main" || names[0] == "_" {
                    Role::Root
                } else {
                    Role::Definition {
                        names,
                        layout: matches!(keyword, "struct" | "enum" | "union" | "trait"),
                    }
                };
                (role, next)
            }
            "impl" => {
                let next = self.end(at, true);
                let (header, open) = self.header(at + 1);
                let own = !header.iter().any(|(_, name)| *name == "for");
                if own && !test {
                    // Calls name these functions. Those of a trait can be
                    // used through the trait, and stay with their impl.
                    self.push(Role::Impl { header }, start..next, open);
                    self.parent = Some(self.found.items.len() - 1);
                    self.items(open + 1, next - 1);
                    self.parent = None;
                    return next;
                }
                (Role::Impl { header }, next)
            }
            "mod" if self.text(at + 2) == "{" => {
                let next = self.group(at + 2);
                if !test {
                    self.found.modules.push(self.text(named));
                    self.items(at + 3, next - 1);
                    return next;
                }
                (Role::Root, next)
            }
            "mod" | "use" => (Role::Root, self.end(at, false)),
            "extern" => (Role::Root, self.end(at, true)),
            "macro_rules" => {
                let next = self.group(at + 3);
                let names = vec![self.text(at + 2)];
                let layout = false;
                (Role::Definition { names, layout }, next)
            }
            _ => {
                let mut open = at;
                while self.name(open).is_some() || self.text(open) == ":" {
                    open += 1;
                }
                assert!(
                    open > at && self.text(open) == "!",
                    "generated Rust has an unknown item: {keyword}"
                );
                let next = self.group(open + 1);
                (Role::Root, next + usize::from(self.text(next) == ";"))
            }
        };
        let role = match (test, pinned) {
            (true, _) => Role::Test,
            (_, true) => Role::Root,
            _ => role,
        };
        self.push(role, start..next, next);
        next
    }

    /// Names that code can use without naming the trait.
    fn members(&self, start: usize, end: usize, names: &mut Vec<&'a str>) {
        for at in start..end {
            if matches!(self.text(at), "fn" | "const" | "type") {
                names.extend(self.name(at + 1));
            }
        }
    }

    /// The names between `impl` and its body, and where the body opens.
    fn header(&self, start: usize) -> (Vec<(&'a str, &'a str)>, usize) {
        let mut names = Vec::new();
        let mut root = "";
        let mut at = start;
        while self.text(at) != "{" {
            if let Some(name) = self.name(at) {
                let continues = at >= start + 2 && self.text(at - 1) == ":" && {
                    let marks = &self.tokens[at - 2..at];
                    marks[0].kind == Kind::Mark(b':') && marks[0].range.end == marks[1].range.start
                };
                if !continues {
                    root = name;
                }
                names.push((root, name));
            }
            at += 1;
        }
        (names, at)
    }

    /// Adds an item that mentions the names before the token `mentions`.
    fn push(&mut self, role: Role<'a>, tokens: Range<usize>, mentions: usize) {
        self.found.items.push(Item {
            role,
            parent: self.parent,
            range: self.start(tokens.start)..self.tokens[tokens.end - 1].range.end,
            mentions: tokens.start..mentions,
        });
    }

    /// Where the item starts, with the comment directly above it. A legal
    /// notice belongs to its file, and stays.
    fn start(&self, first: usize) -> usize {
        let mut start = self.tokens[first].range.start;
        let floor = first
            .checked_sub(1)
            .map_or(0, |last| self.tokens[last].range.end);
        let above = self
            .comments
            .partition_point(|comment| comment.end <= start);
        let mut taken = start;
        for comment in self.comments[..above].iter().rev() {
            let gap = &self.source[comment.end..start];
            let own_line =
                self.source[floor..comment.start.max(floor)].contains('\n') || floor == 0;
            if comment.start < floor || !own_line || gap.matches('\n').count() > 1 {
                break;
            }
            if self.source[comment.clone()].contains("SPDX") {
                return self.tokens[first].range.start;
            }
            start = comment.start;
            taken = start;
        }
        taken
    }
}

/// How a mention is written, which limits what it can refer to.
#[derive(Clone, Copy)]
pub(super) enum Way<'a> {
    /// `name`: never a type's own function.
    Plain,
    /// `value.name`: a field, or a function of a type or trait.
    Member,
    /// `root::name`, with an empty root after `>::`.
    Path(&'a str),
}

/// Calls `visit` with each name that the tokens mention: O(tokens).
pub(super) fn mentions<'a>(
    source: &'a str,
    tokens: &[Token],
    range: Range<usize>,
    mut visit: impl FnMut(Way<'a>, &'a str),
) {
    let name = |at: usize| {
        let text = &source[tokens[at].range.clone()];
        text.strip_prefix("r#").unwrap_or(text)
    };
    // Two marks directly after each other, such as `::` or `..`.
    let pair = |last: usize, mark: u8| {
        last > 0
            && tokens[last - 1..=last]
                .iter()
                .all(|token| token.kind == Kind::Mark(mark))
            && tokens[last - 1].range.end == tokens[last].range.start
    };
    for at in range {
        match tokens[at].kind {
            Kind::Name => {
                let way = match at.checked_sub(1).map(|last| (last, tokens[last].kind)) {
                    Some((last, Kind::Mark(b'.'))) if !pair(last, b'.') => Way::Member,
                    Some((last, Kind::Mark(b':'))) if pair(last, b':') => {
                        let root = last.checked_sub(2);
                        let root = root.filter(|&root| tokens[root].kind == Kind::Name);
                        Way::Path(root.map_or("", name))
                    }
                    // This gives a function its name.
                    Some((last, Kind::Name)) if name(last) == "fn" => continue,
                    _ => Way::Plain,
                };
                visit(way, name(at));
            }
            Kind::Text => {
                format_arguments(&source[tokens[at].range.clone()])
                    .for_each(|name| visit(Way::Plain, name));
            }
            _ => {}
        }
    }
}

/// Names in the braces of a format string can refer to constants.
fn format_arguments(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).filter_map(|rest| {
        let end = rest
            .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}
