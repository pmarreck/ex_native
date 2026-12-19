//! Make the static structure of a bound child list visible to the same
//! planner as an inline list. Each effect runs at the original binding.
//! The original list value remains available to other users.
use super::{Expr, Node, Pass, PatternNode, derived};
use std::collections::{BTreeMap, BTreeSet};

// Walk uses, never move them. A call in a case arm must stay conditional.
// Variable versions disambiguate rebindings in unrelated arms.
fn uses(expr: &mut Expr, visit: &mut impl FnMut(&mut Expr, u32)) {
    match &mut expr.node {
        Node::Assignment { value, .. }
        | Node::Field {
            receiver: value, ..
        } => uses(value, visit),
        Node::Call { module, name, args } => {
            if module.as_deref() == Some("Supervisor")
                && name == "start_link"
                && let [children, _] = args.as_mut_slice()
                && let Node::Variable { version } = children.node
            {
                visit(children, version);
            }
            for arg in args {
                uses(arg, visit);
            }
        }
        Node::Case { subject, clauses } => {
            uses(subject, visit);
            for clause in clauses {
                uses(&mut clause.body, visit);
            }
        }
        Node::Cond { entries } | Node::Map { entries } => {
            for (first, second) in entries {
                uses(first, visit);
                uses(second, visit);
            }
        }
        Node::Block { items } | Node::Tuple { items } => {
            for item in items {
                uses(item, visit);
            }
        }
        Node::List { items, tail } => {
            for item in items {
                uses(item, visit);
            }
            if let Some(tail) = tail {
                uses(tail, visit);
            }
        }
        Node::Receive {
            clauses, timeout, ..
        } => {
            for clause in clauses {
                uses(&mut clause.body, visit);
            }
            if let Some((_, body)) = timeout {
                uses(body, visit);
            }
        }
        Node::Try {
            body,
            success,
            cleanup,
            rescues,
            catches,
            exits,
            errors,
        } => {
            uses(body, visit);
            for clause in success
                .iter_mut()
                .flatten()
                .chain(catches)
                .chain(exits)
                .chain(errors)
            {
                uses(&mut clause.body, visit);
            }
            for rescue in rescues {
                uses(&mut rescue.body, visit);
            }
            if let Some(cleanup) = cleanup {
                uses(cleanup, visit);
            }
        }
        _ => {}
    }
}

pub(super) fn expose(pass: &mut Pass, items: &mut Vec<Expr>) {
    if !items.iter().any(|item|matches!(&item.node,Node::Assignment{value,..} if matches!(value.node,Node::List{tail:None,..}))){return}
    let mut users = BTreeSet::new();
    for item in items.iter_mut() {
        uses(item, &mut |_, version| {
            users.insert(version);
        });
    }
    if users.is_empty() {
        return;
    }
    let mut lists: BTreeMap<u32, usize> = BTreeMap::new();
    for mut item in std::mem::take(items) {
        uses(&mut item, &mut |argument, version| {
            if let Some(&index) = lists.get(&version)
                && let Node::Assignment { value, .. } = &items[index].node
            {
                *argument = copy(value, &argument.id);
            }
        });
        if let Node::Assignment { pattern, value } = &mut item.node
            && let PatternNode::Variable {
                version: Some(version),
            } = pattern.node
            && users.contains(&version)
            && let Node::List {
                items: children,
                tail: None,
            } = &mut value.node
        {
            for child in children {
                save_inputs(pass, child, items);
            }
            lists.insert(version, items.len());
        }
        items.push(item);
    }
}

// Only descend into literal containers. A computed key can make a map
// construction fail, so save that entire expression in sequence.
fn save_inputs(pass: &mut Pass, expr: &mut Expr, prefix: &mut Vec<Expr>) {
    match &mut expr.node {
        Node::Variable { .. } | Node::Atom { .. } | Node::Integer { .. } => {}
        Node::Tuple { items } | Node::List { items, tail: None } => {
            for item in items {
                save_inputs(pass, item, prefix);
            }
        }
        Node::Map { entries }
            if entries
                .iter()
                .all(|(key, _)| matches!(key.node, Node::Atom { .. })) =>
        {
            for (_, item) in entries {
                save_inputs(pass, item, prefix);
            }
        }
        _ => prefix.push(pass.save(expr)),
    }
}

fn copy(expr: &Expr, site: &str) -> Expr {
    let node = match &expr.node {
        Node::Variable { version } => Node::Variable { version: *version },
        Node::Integer { decimal } => Node::Integer {
            decimal: decimal.clone(),
        },
        Node::Atom {
            value,
            inspected,
            ansi,
        } => Node::Atom {
            value: value.clone(),
            inspected: inspected.clone(),
            ansi: ansi.clone(),
        },
        Node::Tuple { items } => Node::Tuple {
            items: items.iter().map(|e| copy(e, site)).collect(),
        },
        Node::List { items, tail: None } => Node::List {
            items: items.iter().map(|e| copy(e, site)).collect(),
            tail: None,
        },
        Node::Map { entries } => Node::Map {
            entries: entries
                .iter()
                .map(|(k, v)| (copy(k, site), copy(v, site)))
                .collect(),
        },
        _ => unreachable!("computed child input already bound"),
    };
    derived(expr, site, node)
}
