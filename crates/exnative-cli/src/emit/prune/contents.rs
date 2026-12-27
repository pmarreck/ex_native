//! Leaves out the content of a union's variant that nothing opens.
//!
//! Code that needs only the tag of a value still made the whole value. A
//! variant loses its content if every mention of it is known: a pattern that
//! ignores the content, or an expression whose content can go without a
//! trace. That is a literal, or a local, one of its fields or a clone of
//! these, if the declarations prove their type. Whatever is unclear keeps the
//! variant as it is.
//!
//! The proof starts at the pattern that binds the local, `A::V0(x) =>`, as
//! the union declares the type of `x`. The fields are followed through tuples
//! and shared values, and have to end at the type of the content. So no code
//! runs for them but that of `Rc` or `Arc`. The type has to be copied by
//! Rust, or be cloned and own nothing but memory (memory.rs). A value that
//! owns something and is moved into the variant stays, since without that it
//! would be released at another time.
//!
//! If only a variant without content used `x`, the pattern gets a `_`. That
//! moves nothing if Rust copies the value, so other bindings stay in use.

use super::Names;
use super::tokens::{Kind, Tokens};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

mod memory;
mod places;

/// The macros whose arguments are expressions.
const EXPRESSIONS: [&str; 2] = ["vec", "format"];

/// The token of a union's name, and its variant.
type Place<'a> = (&'a str, &'a str);

type Unions<'a> = Names<'a, Names<'a, Variant>>;

#[derive(Default)]
struct Variant {
    /// What goes if the content does, with its parentheses.
    contents: Vec<Range<usize>>,
    /// The locals that make it, and those of the patterns that name its
    /// content. Each is the token of a name, and later the binding of that.
    taken: Vec<Taken>,
    opened: Vec<usize>,
    made: bool,
    kept: bool,
    /// The tokens of the type of the content.
    content: Range<usize>,
    /// Whether Rust copies it.
    copied: bool,
}

/// A place such as `x.1`, by the tokens of the local and of the fields.
#[derive(Clone)]
struct Taken {
    local: usize,
    fields: Range<usize>,
}

/// A local that an arm takes from a variant.
struct Binding<'a> {
    name: Range<usize>,
    /// The variant that has the value.
    from: Place<'a>,
    /// The variants that it fills. `None` for any other use.
    uses: Vec<Option<Place<'a>>>,
    /// Whether the arm may have another local with the same name.
    hidden: bool,
}

struct Reader<'a> {
    source: &'a str,
    read: &'a Tokens,
    /// For a bracket, the position of its other half.
    partner: Vec<usize>,
    /// The bracket around each token.
    around: Vec<Option<usize>>,
    /// The tokens of the declaration of each layout.
    layouts: Names<'a, Range<usize>>,
    /// The names that a pattern would compare with instead of binding them.
    constants: HashSet<&'a str>,
}

/// The parts of the source to replace, in order, each with its new text.
/// None has a line break. O(tokens), and for an arm that hands a value on,
/// its tokens again for each arm around it.
pub(super) fn unread(source: &str, read: &Tokens) -> Vec<(Range<usize>, &'static str)> {
    let Some(Found {
        shapes,
        own,
        constants,
    }) = mentions(source, read)
    else {
        return Vec::new();
    };
    let mut reader = Reader::new(source, read);
    reader.constants = constants;
    reader.layouts = reader.layouts(&shapes);
    let (mut unions, types) = reader.unions(&shapes);
    let mut closed = HashSet::new();
    for at in own {
        if reader.variant(at).is_some() {
            closed.extend(reader.headers(at).filter(|name| unions.contains_key(name)));
        }
    }
    for &at in &shapes {
        let name = reader.text(at);
        let Some(union) = unions.get_mut(name) else {
            continue;
        };
        let Some(variant) = reader.variant(at) else {
            // Another name for the union, or an import of its variants.
            let alias = at > 2 && reader.text(at - 1) == "=" && reader.text(at - 3) == "type";
            let import = reader.text(at + 1) == ":" && matches!(reader.text(at + 3), "*" | "{");
            if alias || import {
                closed.insert(name);
            }
            continue;
        };
        let Some(found) = union.get_mut(variant).filter(|found| !found.kept) else {
            continue;
        };
        match reader.mention(at, found.copied) {
            Mention::Ignores => {}
            Mention::Makes => found.made = true,
            Mention::Takes(taken) => {
                found.made = true;
                found.taken.push(taken);
            }
            Mention::Binds => found.opened.push(at + 5),
            Mention::Other => {
                found.kept = true;
                continue;
            }
        }
        found.contents.push(reader.group(at + 4));
    }
    let mut wanted = Vec::new();
    let mut possible = false;
    for (name, union) in &mut unions {
        for variant in union.values_mut() {
            variant.kept |= !variant.made || closed.contains(name);
            if !variant.kept {
                possible = true;
                wanted.extend(variant.taken.iter().map(|taken| taken.local));
                wanted.extend(&variant.opened);
            }
        }
    }
    if !possible {
        return Vec::new();
    }
    wanted.sort_unstable();
    let (bindings, binding_of) = reader.bindings(&shapes, &wanted);
    for variant in unions.values_mut().flat_map(HashMap::values_mut) {
        let known = |taken: &Taken| {
            binding_of.get(&taken.local).is_some_and(|&binding| {
                let binding: &Binding = &bindings[binding];
                let field = types
                    .get(&binding.from)
                    .and_then(|ty| reader.field(ty.clone(), taken.fields.clone()));
                !binding.hidden && field.is_some_and(|ty| reader.same(ty, variant.content.clone()))
            })
        };
        variant.kept |= !variant.taken.iter().all(known);
        if !variant.kept {
            for opened in &mut variant.opened {
                *opened = binding_of[opened];
            }
        }
    }

    // Everything can go until something needs it.
    let mut needed = vec![false; bindings.len()];
    loop {
        let mut changed = false;
        for (binding, needed) in bindings.iter().zip(&mut needed) {
            let stays = |(union, variant): Place<'_>| {
                let union = unions.get(union);
                union
                    .and_then(|union| union.get(variant))
                    .is_none_or(|variant| variant.kept)
            };
            let used = binding.uses.iter().any(|place| place.is_none_or(stays));
            // A binding without a use has to go. It can if its variant loses
            // the content, or if `_` moves nothing either.
            let idle = !used
                && stays(binding.from)
                && !source[binding.name.clone()].starts_with('_')
                && !types
                    .get(&binding.from)
                    .is_some_and(|ty| reader.is_copied(ty));
            changed |= (used || idle) && !std::mem::replace(needed, true);
            if idle {
                for (union, variant) in binding.uses.iter().flatten() {
                    let union = unions.get_mut(union);
                    if let Some(variant) = union.and_then(|union| union.get_mut(variant)) {
                        variant.kept = true;
                    }
                }
            }
        }
        for variant in unions.values_mut().flat_map(HashMap::values_mut) {
            if !variant.kept && variant.opened.iter().any(|&binding| needed[binding]) {
                variant.kept = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let gone = |variant: &&Variant| !variant.kept;
    let contents = unions
        .values()
        .flat_map(HashMap::values)
        .filter(gone)
        .flat_map(|variant| variant.contents.iter().map(|range| (range.clone(), "")));
    let mut edits: Vec<_> = contents.collect();
    edits.sort_by_key(|(range, _)| range.start);
    let ignored: Vec<_> = bindings
        .iter()
        .zip(&needed)
        .filter(|(_, needed)| !**needed)
        .map(|(binding, _)| binding.name.clone())
        .filter(|name| !source[name.clone()].starts_with('_'))
        .filter(|name| {
            let before = edits.partition_point(|(range, _)| range.start <= name.start);
            before == 0 || edits[before - 1].0.end <= name.start
        })
        .collect();
    edits.extend(ignored.into_iter().map(|name| (name, "_")));
    edits.sort_by_key(|(range, _)| range.start);
    edits
}

struct Found<'a> {
    /// The tokens of the names `Shape0` and so on.
    shapes: Vec<usize>,
    /// Those of `Self`.
    own: Vec<usize>,
    constants: HashSet<&'a str>,
}

/// `None` if the program reports its memory, which shows how large values are.
fn mentions<'a>(source: &'a str, read: &Tokens) -> Option<Found<'a>> {
    let bytes = source.as_bytes();
    let (mut shapes, mut own) = (Vec::new(), Vec::new());
    let mut constants = HashSet::new();
    for (at, token) in read.tokens.iter().enumerate() {
        let text = &bytes[token.range.clone()];
        match token.kind {
            Kind::Name => {}
            // The name of a variant, which an import can make a plain one.
            Kind::Other if text[0].is_ascii_alphabetic() => {
                constants.insert(&source[token.range.clone()]);
                continue;
            }
            _ => continue,
        }
        match text {
            [b'S', b'h', b'a', b'p', b'e', number @ ..] => {
                if !number.is_empty() && number.iter().all(u8::is_ascii_digit) {
                    shapes.push(at);
                }
            }
            b"Self" => own.push(at),
            b"size_of" | b"size_of_val" | b"align_of" | b"transmute" => return None,
            // Whatever has one of these names is no local, whichever case the
            // name is in. A type after `as` or `*const` does no harm.
            b"const" | b"static" | b"struct" | b"as" => {
                let mut names = read.tokens[at + 1..].iter();
                let name = names.find(|token| &bytes[token.range.clone()] != b"mut");
                constants.extend(name.map(|token| &source[token.range.clone()]));
            }
            _ => {}
        }
    }
    Some(Found {
        shapes,
        own,
        constants,
    })
}

enum Mention {
    Ignores,
    /// Makes the variant from a literal.
    Makes,
    Takes(Taken),
    /// A pattern that names the content.
    Binds,
    Other,
}

impl<'a> Reader<'a> {
    fn new(source: &'a str, read: &'a Tokens) -> Self {
        let mut partner = vec![0; read.tokens.len()];
        let mut around = Vec::with_capacity(read.tokens.len());
        let mut open = Vec::new();
        for (at, token) in read.tokens.iter().enumerate() {
            if let Kind::Mark(b')' | b']' | b'}') = token.kind
                && let Some(start) = open.pop()
            {
                partner[start] = at;
                partner[at] = start;
            }
            around.push(open.last().copied());
            if let Kind::Mark(b'(' | b'[' | b'{') = token.kind {
                open.push(at);
            }
        }
        Self {
            source,
            read,
            partner,
            around,
            layouts: Names::default(),
            constants: HashSet::new(),
        }
    }

    fn text(&self, at: usize) -> &'a str {
        self.read
            .tokens
            .get(at)
            .map_or("", |token| &self.source[token.range.clone()])
    }

    /// The text from one token to another, with both.
    fn between(&self, first: usize, last: usize) -> &'a str {
        let tokens = &self.read.tokens;
        &self.source[tokens[first].range.start..tokens[last].range.end]
    }

    /// The bytes of a bracket and what is in it.
    fn group(&self, open: usize) -> Range<usize> {
        let tokens = &self.read.tokens;
        tokens[open].range.start..tokens[self.partner[open]].range.end
    }

    /// The variants whose content might go, by the union, and the types of all
    /// contents. A union that derives more than `Clone` compares or hashes its
    /// contents.
    fn unions(&self, shapes: &[usize]) -> (Unions<'a>, HashMap<Place<'a>, Range<usize>>) {
        let mut unions = Names::default();
        let mut types = HashMap::new();
        let mut memory = Names::default();
        for &at in shapes {
            // A name that is declared twice has an empty layout.
            let layout = self.layouts.get(self.text(at));
            if at < 8
                || self.text(at - 1) != "enum"
                || self.text(at + 1) != "{"
                || layout.is_none_or(Range::is_empty)
            {
                continue;
            }
            let compared = self.between(at - 8, at - 2) != "#[derive(Clone)]";
            let end = self.partner[at + 1];
            let mut variants = Names::default();
            let mut next = at + 2;
            while next < end && self.text(next + 1) == "(" {
                let close = self.partner[next + 1];
                let content = next + 2..close;
                types.insert((self.text(at), self.text(next)), content.clone());
                let copied = self.is_copied(&content);
                if !compared && (copied || self.owns_memory(content.clone(), &mut memory)) {
                    let variant = Variant {
                        contents: vec![self.group(next + 1)],
                        content,
                        copied,
                        ..Variant::default()
                    };
                    variants.insert(self.text(next), variant);
                }
                next = close + 2;
            }
            unions.insert(self.text(at), variants);
        }
        (unions, types)
    }

    /// The locals that an arm takes from a variant and uses, and the binding
    /// for the token of each use and of each such pattern.
    /// Only for the names at the tokens in `wanted`, which are in order.
    fn bindings(
        &self,
        shapes: &[usize],
        wanted: &[usize],
    ) -> (Vec<Binding<'a>>, HashMap<usize, usize>) {
        let mut bindings = Vec::new();
        let mut binding_of = HashMap::new();
        for &shape in shapes {
            let at = shape + 5;
            let name = self.text(at);
            let arm = self.is_local(at)
                && self.variant(shape).is_some()
                && self.text(at - 1) == "("
                && self.text(at + 1) == ")"
                && self.is_arrow(at + 2);
            if !arm {
                continue;
            }
            let first = at + 4;
            let end = if self.text(first) == "{" {
                self.partner[first]
            } else {
                self.arm_end(first)
            };
            let inside = &wanted[wanted.partition_point(|&local| local < at)..];
            if !inside
                .iter()
                .take_while(|&&local| local < end)
                .any(|&local| self.text(local) == name)
            {
                continue;
            }
            let shown = format!("{{{name}");
            let mut uses = Vec::new();
            let mut hidden = false;
            for used in first..end {
                match self.read.tokens[used].kind {
                    // A field or method may have the same name.
                    Kind::Name if self.text(used) == name && self.text(used - 1) != "." => {
                        uses.push(self.filled(used));
                        hidden |= !self.is_expression(used, used + 1);
                        // A pattern in the arm with the same name comes later
                        // and takes its own uses.
                        binding_of.insert(used, bindings.len());
                    }
                    // A text to format can name it.
                    Kind::Text if self.text(used).contains(&shown) => {
                        uses.push(None);
                    }
                    _ => {}
                }
            }
            binding_of.insert(at, bindings.len());
            bindings.push(Binding {
                name: self.read.tokens[at].range.clone(),
                from: (self.text(at - 5), self.text(at - 2)),
                uses,
                hidden,
            });
        }
        (bindings, binding_of)
    }

    /// The variant that is made from the local at this token, or a clone.
    fn filled(&self, local: usize) -> Option<Place<'a>> {
        let mut open = self.around[local]?;
        if self.variant(open.checked_sub(4)?).is_none() {
            // The parentheses of `(*x).clone()`.
            open = self.around[open]?;
        }
        let start = open.checked_sub(4)?;
        let variant = self.variant(start)?;
        let fills = self
            .place(open, true)
            .is_some_and(|taken| taken.local == local)
            && self.is_expression(start, self.partner[open] + 1);
        fills.then_some((self.text(start), variant))
    }

    /// `=>`
    fn is_arrow(&self, at: usize) -> bool {
        self.text(at) == "="
            && self.text(at + 1) == ">"
            && self.read.tokens[at].range.end == self.read.tokens[at + 1].range.start
    }

    /// The end of an arm without braces.
    fn arm_end(&self, mut at: usize) -> usize {
        loop {
            match self.text(at) {
                "" | "," | ")" | "]" | "}" => return at,
                "(" | "[" | "{" => at = self.partner[at] + 1,
                _ => at += 1,
            }
        }
    }

    /// The names in the headers of the blocks around a token.
    fn headers(&self, at: usize) -> impl Iterator<Item = &'a str> {
        std::iter::successors(self.around[at], |&open| self.around[open])
            .filter(|&open| self.text(open) == "{")
            .flat_map(|open| {
                (0..open)
                    .rev()
                    .map(|at| self.text(at))
                    .take_while(|text| !matches!(*text, "{" | "}" | ";"))
            })
    }

    /// The variant in `Union::V0`.
    fn variant(&self, at: usize) -> Option<&'a str> {
        let name = self.text(at + 3);
        let path = self.text(at + 1) == ":" && self.text(at + 2) == ":";
        (path && name.strip_prefix('V').is_some_and(is_number)).then_some(name)
    }

    /// What the mention of a variant at `start` does with its content.
    fn mention(&self, start: usize, copied: bool) -> Mention {
        let (open, content) = (start + 4, start + 5);
        // Without a content, the variant is a function.
        if self.text(open) != "(" {
            return Mention::Other;
        }
        let close = self.partner[open];
        let single = close == content + 1;
        if single && self.text(content) == "_" {
            return Mention::Ignores;
        }
        if !self.is_expression(start, close + 1) {
            return if single && self.is_local(content) && self.is_arrow(content + 2) {
                Mention::Binds
            } else {
                Mention::Other
            };
        }
        if let Some(taken) = self.place(open, copied) {
            return Mention::Takes(taken);
        }
        let literal = match self.read.tokens[content].kind {
            Kind::Text => true,
            Kind::Other => self.text(content).as_bytes()[0].is_ascii_digit(),
            Kind::Name => matches!(self.text(content), "true" | "false"),
            Kind::Mark(_) => false,
        };
        if copied && single && literal {
            Mention::Makes
        } else {
            Mention::Other
        }
    }

    /// Whether what ends before `next` is surely no pattern.
    fn is_expression(&self, start: usize, mut next: usize) -> bool {
        let mut around = self.around[start];
        loop {
            let equals = |at: usize| self.text(at) == "=";
            let pattern = match self.text(next) {
                // `=>`, or the end of the pattern of a `let`.
                "=" => {
                    !(equals(next + 1)
                        && self.read.tokens[next].range.end
                            == self.read.tokens[next + 1].range.start)
                }
                "|" | "if" | "in" | ":" | "@" => true,
                _ => false,
            };
            if pattern {
                return false;
            }
            if !matches!(self.text(next), "," | ")" | "]" | "}") {
                return true;
            }
            let Some(open) = around else {
                return false;
            };
            let after = self.partner[open] + 1;
            match self.text(open) {
                // The block of an arm.
                "{" if open > 1 && self.is_arrow(open - 2) => return true,
                // An arm, a field or the end of a block. Only the pattern of
                // a struct could be followed by one of these.
                "{" => {
                    return !matches!(
                        self.text(after),
                        "=" | "|" | "if" | "in" | ":" | "@" | "," | ")" | "]"
                    );
                }
                // The arguments of a macro can be patterns.
                _ if open > 0
                    && self.text(open - 1) == "!"
                    && !EXPRESSIONS.contains(&self.text(open - 2)) =>
                {
                    return false;
                }
                _ => {}
            }
            next = after;
            around = self.around[open];
        }
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests;
