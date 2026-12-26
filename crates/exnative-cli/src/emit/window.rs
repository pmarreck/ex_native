//! Fused loads of adjacent fixed-width integer fields.
//!
//! Binding several big-endian integer fields of one binary subject loads the
//! bytes that cover them once and extracts each field with shifts, instead
//! of resolving and loading every field separately.

use crate::analysis::{BitPosition, ExprKind, MatchStep, TypedExpr};
use crate::wire::BitOrder;
use std::cell::RefCell;
use std::fmt::Write as _;

// The widest span that one eight-byte load covers at any bit offset.
const MAX_SPAN: usize = 56;

struct Field {
    subject: usize,
    start: usize,
    end: usize,
    signed: bool,
}

struct Member {
    field: Field,
    window: usize,
    first: usize,
    span: usize,
}

thread_local! {
    static MEMBERS: RefCell<Vec<Member>> = const { RefCell::new(Vec::new()) };
    static NEXT: RefCell<usize> = const { RefCell::new(0) };
}

fn field_of(value: &TypedExpr) -> Option<Field> {
    let ExprKind::CaseValue { subject, steps } = &value.kind else {
        return None;
    };
    let [
        MatchStep::Bits {
            start: BitPosition::Constant(start),
            end: BitPosition::Constant(end),
            order: BitOrder::Big,
            signed,
            wide: false,
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    (*end > *start && end - start <= MAX_SPAN).then_some(Field {
        subject: *subject,
        start: *start,
        end: *end,
        signed: *signed,
    })
}

/// Plans the fused loads for the bindings of one clause. Returns the window
/// declarations to emit first; field reads then go through `read`. Call
/// `finish` after the bindings are emitted.
pub(super) fn plan<'a>(values: impl Iterator<Item = &'a TypedExpr>) -> String {
    let mut fields: Vec<Field> = values.filter_map(field_of).collect();
    fields.sort_by_key(|field| (field.subject, field.start));
    let mut declarations = String::new();
    let mut members = Vec::new();
    let mut index = 0;
    while index < fields.len() {
        let first = fields[index].start;
        let subject = fields[index].subject;
        let mut last = index;
        while last + 1 < fields.len()
            && fields[last + 1].subject == subject
            && fields[last + 1].end - first <= MAX_SPAN
        {
            last += 1;
        }
        // A window pays off for two or more distinct fields.
        let span = fields[index..=last]
            .iter()
            .map(|field| field.end)
            .max()
            .unwrap_or(first)
            - first;
        let group = last - index + 1;
        if group >= 2 && super::view::use_view(subject) {
            let window = NEXT.with(|next| {
                let mut next = next.borrow_mut();
                *next += 1;
                *next
            });
            write!(
                declarations,
                "let _window{window} = _case_view{subject}.window({first}, {span}); "
            )
            .unwrap();
            for field in fields.drain(index..=last).rev() {
                members.push(Member {
                    field,
                    window,
                    first,
                    span,
                });
            }
        } else {
            index += 1;
        }
    }
    MEMBERS.with(|table| table.borrow_mut().extend(members));
    declarations
}

pub(super) fn finish() {
    MEMBERS.with(|table| table.borrow_mut().clear());
}

/// The extraction of the field at `start..end` of `subject`, if planned. It
/// is a cast or a shift, so more than an argument has to group it.
pub(super) fn read(subject: usize, start: usize, end: usize, signed: bool) -> Option<String> {
    MEMBERS.with(|table| {
        let table = table.borrow();
        let member = table.iter().find(|member| {
            member.field.subject == subject
                && member.field.start == start
                && member.field.end == end
                && member.field.signed == signed
        })?;
        let width = end - start;
        let shift = member.span - (start - member.first) - width;
        let raw = format!(
            "((_window{} >> {shift}) & {})",
            member.window,
            if width == 64 {
                u64::MAX
            } else {
                (1u64 << width) - 1
            }
        );
        Some(if signed {
            format!("(({raw} << {}) as i64) >> {}", 64 - width, 64 - width)
        } else {
            format!("{raw} as i64")
        })
    })
}
