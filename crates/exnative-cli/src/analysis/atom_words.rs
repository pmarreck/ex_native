use super::{BitPartKind, BitWidth, CaseClause, ExprKind, Program, TypedExpr};
use crate::diagnostic::Diagnostic;
use std::collections::{BTreeMap, BTreeSet};

include!("../runtime/whitespace.rs");

const MAX_ALTERNATIVES: usize = 256;

pub type Domains = BTreeMap<String, Values>;
type Values = BTreeSet<Vec<u8>>;
type Bindings = BTreeMap<u32, Option<Values>>;

pub fn resolve(program: &Program) -> Result<Domains, Diagnostic> {
    let mut domains = Domains::new();
    for function in program.functions.values() {
        collect(&function.body, &Bindings::new(), &mut domains)?;
    }
    Ok(domains)
}

fn domain_error(expr: &TypedExpr) -> Diagnostic {
    Diagnostic::error(
        "EXN-TYPE-UNRESOLVED",
        "interpolated atom word sigil requires a statically bounded set of text values",
    )
    .at(&expr.span)
}

fn collect(expr: &TypedExpr, bindings: &Bindings, domains: &mut Domains) -> Result<(), Diagnostic> {
    match &expr.kind {
        ExprKind::AtomWords(text) => {
            let domain = text_values(text, bindings).ok_or_else(|| domain_error(expr))?;
            let combined = domains.entry(expr.id.clone()).or_default();
            combined.extend(domain);
            if combined.len() > MAX_ALTERNATIVES {
                return Err(domain_error(expr));
            }
            collect(text, bindings, domains)?;
        }
        ExprKind::Case {
            subjects, clauses, ..
        } => {
            for subject in subjects {
                collect(subject, bindings, domains)?;
            }
            for clause in clauses {
                let bindings = clause_bindings(clause, subjects, bindings);
                for child in clause
                    .checks
                    .iter()
                    .flat_map(|check| check.expressions())
                    .chain(&clause.guards)
                    .chain(std::iter::once(&clause.body))
                {
                    collect(child, &bindings, domains)?;
                }
            }
        }
        _ => {
            for child in expr.children() {
                collect(child, bindings, domains)?;
            }
        }
    }
    Ok(())
}

fn clause_bindings(clause: &CaseClause, subjects: &[TypedExpr], outer: &Bindings) -> Bindings {
    let mut bindings = outer.clone();
    for (version, projection) in &clause.bindings {
        let choices = match &projection.kind {
            ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                text_values(&subjects[*subject], outer)
            }
            _ => None,
        };
        bindings.insert(*version, choices);
    }
    bindings
}

// Compute a conservative set of outcomes and leave the original expression in
// the program. The runtime still evaluates its guards, bindings, and effects.
fn text_values(expr: &TypedExpr, bindings: &Bindings) -> Option<Values> {
    let value = match &expr.kind {
        ExprKind::Binary(bytes) => bytes.clone(),
        ExprKind::Atom(atom) if atom == "nil" => Vec::new(),
        ExprKind::Atom(atom) => atom.as_bytes().to_vec(),
        ExprKind::Integer(number) => number.to_string().into_bytes(),
        ExprKind::LargeInteger(number) => number.as_bytes().to_vec(),
        ExprKind::Variable(version) => return bindings.get(version)?.clone(),
        ExprKind::StringChars(value) => return text_values(value, bindings),
        ExprKind::Block(items) => return text_values(items.last()?, bindings),
        ExprKind::Case {
            subjects, clauses, ..
        } => {
            let mut branches = Values::new();
            for clause in clauses.iter().filter(|clause| !clause.body.diverges()) {
                let bindings = clause_bindings(clause, subjects, bindings);
                branches.extend(text_values(&clause.body, &bindings)?);
                if branches.len() > MAX_ALTERNATIVES {
                    return None;
                }
            }
            return (!branches.is_empty()).then_some(branches);
        }
        ExprKind::BitBuild(parts) => {
            let mut values = Values::from([Vec::new()]);
            for part in parts {
                if !matches!(part.kind, BitPartKind::Slice(BitWidth::Remaining(_))) {
                    return None;
                }
                values = concatenate(values, text_values(&part.value, bindings)?)?;
            }
            return Some(values);
        }
        _ => return None,
    };
    Some(Values::from([value]))
}

fn concatenate(left: Values, right: Values) -> Option<Values> {
    let mut result = Values::new();
    for prefix in left {
        for suffix in &right {
            result.insert([prefix.as_slice(), suffix.as_slice()].concat());
            if result.len() > MAX_ALTERNATIVES {
                return None;
            }
        }
    }
    Some(result)
}

pub enum WordError {
    InvalidEncoding,
    LongAtom,
}

pub fn atoms(text: &[u8]) -> Result<Vec<&str>, WordError> {
    word_ranges(text)
        .map(|range| {
            let word = std::str::from_utf8(&text[range]).map_err(|_| WordError::InvalidEncoding)?;
            if word.chars().count() > 255 {
                return Err(WordError::LongAtom);
            }
            Ok(word)
        })
        .collect()
}
