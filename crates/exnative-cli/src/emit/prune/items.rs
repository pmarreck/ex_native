//! The items of generated Rust, inside of modules too, with the names that
//! each defines and refers to.

use super::tokens::{Kind, Token, Tokens};
use std::collections::HashSet;
use std::ops::Range;

/// Where imports take the names of libraries from.
const LIBRARIES: [&str; 5] = ["std", "core", "alloc", "tokio", "socket2"];

pub(super) enum Role<'a> {
    /// Kept: `main`, macro calls other than `thread_local`, and imports other
    /// than a private one of a single name from a module of the program.
    Root,
    /// Compiled only for tests of the runtime itself.
    Test,
    /// Kept when a kept item refers to one of the names. A trait can be
    /// used through its methods alone, so their names count as well.
    Definition { names: Vec<&'a str>, layout: bool },
    /// A `thread_local` block, kept when a kept item refers to one of its
    /// variables.
    Variables(Vec<&'a str>),
    /// Kept with the types and traits that its header names outside of
    /// bounds, each with the first name of its path.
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
    /// Type aliases and the names that imports give to what they rename,
    /// other than parts of libraries. Each has the last name of the path
    /// that it stands for, if it stands for a path.
    pub aliases: Vec<(&'a str, Option<&'a str>)>,
    /// The tokens that name the variants of enums.
    pub variants: Vec<usize>,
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
            aliases: Vec::new(),
            variants: Vec::new(),
        },
        parent: None,
        imports: Vec::new(),
    };
    reader.items(0, read.tokens.len());
    reader.imports();
    reader.found
}

struct Reader<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    comments: &'t [Range<usize>],
    found: Items<'a>,
    parent: Option<usize>,
    /// The private imports of a single name.
    imports: Vec<Import<'a>>,
}

struct Import<'a> {
    item: usize,
    /// The first name of the path.
    root: &'a str,
    /// The last name of the path, and the name that the import gives it.
    target: &'a str,
    name: &'a str,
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
        let public = self.text(at) == "pub";
        if public {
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
                if keyword == "enum" {
                    self.variants(named, next - 1);
                }
                if keyword == "type" {
                    self.alias(named, next);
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
            "use" => {
                let next = self.end(at, false);
                if !LIBRARIES.contains(&self.text(at + 1)) {
                    for at in at..next {
                        if self.text(at) == "as"
                            && let Some(name) = self.name(at + 1)
                        {
                            self.found.aliases.push((name, self.name(at - 1)));
                        }
                    }
                }
                if !public {
                    self.import(at + 1, next - 1);
                }
                (Role::Root, next)
            }
            "mod" => (Role::Root, self.end(at, false)),
            // The functions of a library that is linked, each used or not.
            "extern" if self.text(at + 2) == "{" && !test => {
                let next = self.group(at + 2);
                self.items(at + 3, next - 1);
                return next;
            }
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
                let names = match keyword {
                    "thread_local" => self.statics(open + 2, next - 1),
                    _ => Vec::new(),
                };
                let role = if names.is_empty() {
                    Role::Root
                } else {
                    Role::Variables(names)
                };
                (role, next + usize::from(self.text(next) == ";"))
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

    /// Notes the import between two tokens if it has a single name. Its item
    /// is the next one.
    fn import(&mut self, start: usize, end: usize) {
        let single = (start..end).all(|at| self.name(at).is_some() || self.text(at) == ":");
        let (Some(root), Some(name), true) = (self.name(start), self.name(end - 1), single) else {
            return;
        };
        let renamed = end - start > 2 && self.text(end - 2) == "as";
        let target = if renamed { self.text(end - 3) } else { name };
        self.imports.push(Import {
            item: self.found.items.len(),
            root,
            target,
            name,
        });
    }

    /// An import from a module of the program stays only when something
    /// mentions its name. That of a trait can be used through the methods
    /// alone. All modules and traits are known only after the whole source.
    fn imports(&mut self) {
        let modules: HashSet<_> = self.found.modules.iter().copied().collect();
        let traits: HashSet<_> = self
            .found
            .items
            .iter()
            .filter_map(|item| match &item.role {
                Role::Definition { names, .. } if names.len() > 1 => Some(names[0]),
                _ => None,
            })
            .collect();
        for import in &self.imports {
            if modules.contains(import.root)
                && !traits.contains(import.target)
                && import.name != "_"
            {
                self.found.items[import.item].role = Role::Definition {
                    names: vec![import.name],
                    layout: false,
                };
            }
        }
    }

    /// The variables that a `thread_local` block defines.
    fn statics(&self, start: usize, end: usize) -> Vec<&'a str> {
        let defined = (start..end).filter(|&at| self.text(at) == "static");
        defined.filter_map(|at| self.name(at + 1)).collect()
    }

    /// Names that code can use without naming the trait.
    fn members(&self, start: usize, end: usize, names: &mut Vec<&'a str>) {
        for at in start..end {
            if matches!(self.text(at), "fn" | "const" | "type") {
                names.extend(self.name(at + 1));
            }
        }
    }

    /// Notes an alias, whose definition ends before `end`.
    fn alias(&mut self, named: usize, end: usize) {
        let mut at = named;
        while at < end && self.text(at) != "=" {
            at += 1;
        }
        at += 1;
        while self.name(at).is_some() && self.text(at + 1) == ":" {
            at += 3;
        }
        let path = matches!(self.text(at + 1), ";" | "<");
        let target = self.name(at).filter(|_| path);
        self.found.aliases.push((self.text(named), target));
    }

    /// Notes the names of the variants in the body that ends at `end`.
    fn variants(&mut self, start: usize, end: usize) {
        let mut at = start;
        while self.text(at) != "{" {
            at += 1;
        }
        at += 1;
        while at < end {
            while self.text(at) == "#" {
                at = self.group(at + 1);
            }
            self.found.variants.push(at);
            while at < end && self.text(at) != "," {
                let open = matches!(self.text(at), "(" | "[" | "{");
                at = if open { self.group(at) } else { at + 1 };
            }
            at += 1;
        }
    }

    /// The position after the generic parameters that open here, if any do.
    fn parameters(&self, start: usize) -> usize {
        let mut at = start;
        let mut depth = 0;
        loop {
            match self.text(at) {
                "<" => depth += 1,
                // The arrow of a function type closes nothing.
                ">" if self.text(at - 1) != "-" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return if at == start { at } else { at + 1 };
            }
            at += 1;
        }
    }

    /// The names between `impl` and its body, and where the body opens.
    /// Bounds are left out: the impl brings their traits along.
    fn header(&self, start: usize) -> (Vec<(&'a str, &'a str)>, usize) {
        let mut names = Vec::new();
        let mut root = "";
        let mut at = self.parameters(start);
        let mut bounds = false;
        while self.text(at) != "{" {
            bounds |= self.text(at) == "where";
            if let Some(name) = self.name(at).filter(|_| !bounds) {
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
    /// `value.name(` or `value.name::<`: a function of a type or trait.
    Member,
    /// `self.name(`: that of the type itself, if it has one.
    OnSelf,
    /// `root::name`, with an empty root after `>::` and for the argument of
    /// a macro.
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
    let single_colon = |at: usize| {
        let colon =
            |at: usize| matches!(tokens.get(at), Some(token) if token.kind == Kind::Mark(b':'));
        colon(at) && !(colon(at + 1) && pair(at + 1, b':'))
    };
    // A macro can take the brackets and the arguments as one, `$arguments`.
    let called = |at: usize| match tokens.get(at).map(|token| token.kind) {
        Some(Kind::Mark(b'(' | b'$')) => true,
        Some(Kind::Mark(b':')) => !single_colon(at),
        _ => false,
    };
    for at in range {
        match tokens[at].kind {
            Kind::Name => {
                let way = match at.checked_sub(1).map(|last| (last, tokens[last].kind)) {
                    Some((last, Kind::Mark(b'.'))) if !pair(last, b'.') => {
                        if !called(at + 1) {
                            // A field.
                            continue;
                        }
                        let on_self = last.checked_sub(1).is_some_and(|value| {
                            let field = value > 0 && tokens[value - 1].kind == Kind::Mark(b'.');
                            tokens[value].kind == Kind::Name && name(value) == "self" && !field
                        });
                        if on_self { Way::OnSelf } else { Way::Member }
                    }
                    Some((last, Kind::Mark(b':'))) if pair(last, b':') => {
                        let root = last.checked_sub(2);
                        let root = root.filter(|&root| {
                            let argument = root > 0 && tokens[root - 1].kind == Kind::Mark(b'$');
                            tokens[root].kind == Kind::Name && !argument
                        });
                        Way::Path(root.map_or("", name))
                    }
                    // This gives a function its name.
                    Some((last, Kind::Name)) if name(last) == "fn" => continue,
                    // This gives a field, a parameter or a binding its type
                    // or value.
                    _ if single_colon(at + 1) => continue,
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
