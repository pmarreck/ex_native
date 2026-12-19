//! Make the static structure of a bound child list visible to the same
//! planner as an inline list. Each effect runs at the original binding.
//! The original list value remains available to other users.
use super::{Expr, Node, Pass, PatternNode, derived};
use std::collections::{BTreeMap, BTreeSet};

fn operand(expr: &mut Expr) -> Option<&mut Expr> {
    let value = match &mut expr.node {
        Node::Assignment { value, .. } => value.as_mut(),
        _ => expr,
    };
    if let Node::Call {
        module: Some(module),
        name,
        args,
    } = &mut value.node
        && module == "Supervisor"
        && name == "start_link"
        && args.len() == 2
    {
        Some(&mut args[0])
    } else {
        None
    }
}

pub(super) fn expose(pass: &mut Pass, items: &mut Vec<Expr>) {
    let users: BTreeSet<_> = items
        .iter_mut()
        .filter_map(operand)
        .filter_map(|expr| match expr.node {
            Node::Variable { version } => Some(version),
            _ => None,
        })
        .collect();
    if users.is_empty() {
        return;
    }
    let mut lists: BTreeMap<u32, usize> = BTreeMap::new();
    for mut item in std::mem::take(items) {
        if let Some(argument) = operand(&mut item)
            && let Node::Variable { version } = argument.node
            && let Some(&index) = lists.get(&version)
            && let Node::Assignment { value, .. } = &items[index].node
        {
            *argument = copy(value, &argument.id);
        }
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
