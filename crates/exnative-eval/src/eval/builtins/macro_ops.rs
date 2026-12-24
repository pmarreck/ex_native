//! `Macro` AST traversal, literal inspection, and naming builtins for
//! compile-time macro evaluation.

use crate::eval::Frame;
use crate::{Evaluated, Value, unsupported};

impl Frame<'_> {
    pub(super) fn macro_builtin(&self, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (function, args) {
            ("var", [Value::Atom(var_name), Value::Atom(context)]) => Some(Ok(Value::tuple(vec![
                Value::atom(var_name),
                Value::list(vec![]),
                Value::atom(context),
            ]))),
            ("inspect_atom", [Value::Atom(kind), Value::Atom(atom)]) => {
                let text = match kind.as_str() {
                    "literal" => crate::kernel::inspect_atom_literal(atom),
                    "remote_call" => atom.clone(),
                    _ => return None,
                };
                Some(Ok(Value::Binary(text.into_bytes())))
            }
            ("quoted_literal?", [ast]) => Some(Ok(Value::boolean(is_quoted_literal(ast)))),
            ("underscore", [Value::Binary(bytes)]) => Some(macro_underscore(bytes)),
            ("camelize", [Value::Binary(bytes)]) => Some(macro_camelize(bytes)),
            ("update_meta", [ast, fun]) => Some(self.macro_update_meta(ast, fun)),
            ("prewalk", [ast, fun]) => Some(self.macro_walk_no_acc(ast, Some(fun), None)),
            ("prewalk", [ast, acc, fun]) => {
                Some(self.macro_traverse(ast.clone(), acc.clone(), Some(fun), None))
            }
            ("postwalk", [ast, fun]) => Some(self.macro_walk_no_acc(ast, None, Some(fun))),
            ("postwalk", [ast, acc, fun]) => {
                Some(self.macro_traverse(ast.clone(), acc.clone(), None, Some(fun)))
            }
            ("traverse", [ast, acc, pre, post]) => {
                Some(self.macro_traverse(ast.clone(), acc.clone(), Some(pre), Some(post)))
            }
            _ => None,
        }
    }

    fn macro_update_meta(&self, ast: &Value, fun: &Value) -> Evaluated<Value> {
        let Value::Tuple(parts) = ast else {
            return Ok(ast.clone());
        };
        if parts.len() != 3 {
            return Ok(ast.clone());
        }
        let new_meta = self.apply(fun.clone(), vec![parts[1].clone()])?;
        Ok(Value::tuple(vec![
            parts[0].clone(),
            new_meta,
            parts[2].clone(),
        ]))
    }

    fn macro_walk_no_acc(
        &self,
        ast: &Value,
        pre: Option<&Value>,
        post: Option<&Value>,
    ) -> Evaluated<Value> {
        let current = match pre {
            Some(fun) => self.apply(fun.clone(), vec![ast.clone()])?,
            None => ast.clone(),
        };
        let walked = match current {
            Value::Tuple(mut parts) if parts.len() == 3 => {
                let args = parts.pop().unwrap();
                let meta = parts.pop().unwrap();
                let form = parts.pop().unwrap();
                let form = if matches!(form, Value::Tuple(_)) {
                    self.macro_walk_no_acc(&form, pre, post)?
                } else {
                    form
                };
                let args = match args {
                    Value::List { items, tail: None } => {
                        let walked_items = items
                            .iter()
                            .map(|item| self.macro_walk_no_acc(item, pre, post))
                            .collect::<Evaluated<Vec<_>>>()?;
                        Value::list(walked_items)
                    }
                    other => other,
                };
                Value::tuple(vec![form, meta, args])
            }
            Value::Tuple(mut parts) if parts.len() == 2 => {
                let right = parts.pop().unwrap();
                let left = parts.pop().unwrap();
                let left = self.macro_walk_no_acc(&left, pre, post)?;
                let right = self.macro_walk_no_acc(&right, pre, post)?;
                Value::tuple(vec![left, right])
            }
            Value::List { items, tail: None } => {
                let walked_items = items
                    .iter()
                    .map(|item| self.macro_walk_no_acc(item, pre, post))
                    .collect::<Evaluated<Vec<_>>>()?;
                Value::list(walked_items)
            }
            other => other,
        };
        match post {
            Some(fun) => self.apply(fun.clone(), vec![walked]),
            None => Ok(walked),
        }
    }

    fn macro_traverse(
        &self,
        ast: Value,
        mut acc: Value,
        pre: Option<&Value>,
        post: Option<&Value>,
    ) -> Evaluated<Value> {
        let current = match pre {
            Some(fun) => {
                let (next_ast, next_acc) = unpack_pair(self.apply(fun.clone(), vec![ast, acc])?)?;
                acc = next_acc;
                next_ast
            }
            None => ast,
        };
        let walked = match current {
            Value::Tuple(mut parts) if parts.len() == 3 => {
                let args = parts.pop().unwrap();
                let meta = parts.pop().unwrap();
                let form = parts.pop().unwrap();
                let form = if matches!(form, Value::Tuple(_)) {
                    let (next_form, next_acc) =
                        unpack_pair(self.macro_traverse(form, acc, pre, post)?)?;
                    acc = next_acc;
                    next_form
                } else {
                    form
                };
                let args = match args {
                    Value::List { items, tail: None } => {
                        let mut out = Vec::with_capacity(items.len());
                        for item in items {
                            let (next_item, next_acc) =
                                unpack_pair(self.macro_traverse(item, acc, pre, post)?)?;
                            acc = next_acc;
                            out.push(next_item);
                        }
                        Value::list(out)
                    }
                    other => other,
                };
                Value::tuple(vec![form, meta, args])
            }
            Value::Tuple(mut parts) if parts.len() == 2 => {
                let right = parts.pop().unwrap();
                let left = parts.pop().unwrap();
                let (left, next_acc) = unpack_pair(self.macro_traverse(left, acc, pre, post)?)?;
                let (right, next_acc) =
                    unpack_pair(self.macro_traverse(right, next_acc, pre, post)?)?;
                acc = next_acc;
                Value::tuple(vec![left, right])
            }
            Value::List { items, tail: None } => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    let (next_item, next_acc) =
                        unpack_pair(self.macro_traverse(item, acc, pre, post)?)?;
                    acc = next_acc;
                    out.push(next_item);
                }
                Value::list(out)
            }
            other => other,
        };
        match post {
            Some(fun) => self.apply(fun.clone(), vec![walked, acc]),
            None => Ok(Value::tuple(vec![walked, acc])),
        }
    }
}

fn unpack_pair(val: Value) -> Evaluated<(Value, Value)> {
    let Value::Tuple(mut parts) = val else {
        return unsupported("Macro.traverse callback returning a non-pair");
    };
    if parts.len() != 2 {
        return unsupported("Macro.traverse callback returning a non-pair");
    }
    let second = parts.pop().unwrap();
    let first = parts.pop().unwrap();
    Ok((first, second))
}

fn is_quoted_literal(ast: &Value) -> bool {
    match ast {
        Value::Atom(_) | Value::Int(_) | Value::Big(_) | Value::Float(_) | Value::Binary(_) => true,
        Value::List { items, tail: None } => items.iter().all(is_quoted_literal),
        Value::Tuple(parts) if parts.len() == 2 => {
            is_quoted_literal(&parts[0]) && is_quoted_literal(&parts[1])
        }
        Value::Tuple(parts) if parts.len() == 3 => match &parts[0] {
            Value::Atom(head) if head == "{}" => match &parts[2] {
                Value::List { items, tail: None } => items.iter().all(is_quoted_literal),
                _ => false,
            },
            Value::Atom(head) if head == "%{}" => is_literal_map_pairs(&parts[2]),
            Value::Atom(head) if head == "%" => match &parts[2] {
                Value::List { items, tail: None } if items.len() == 2 => {
                    is_literal_struct_name(&items[0])
                        && matches!(&items[1], Value::Tuple(m) if m.len() == 3 && matches!(&m[0], Value::Atom(a) if a == "%{}") && is_literal_map_pairs(&m[2]))
                }
                _ => false,
            },
            Value::Atom(head) if head == "__aliases__" => is_literal_alias(&parts[2]),
            _ => false,
        },
        _ => false,
    }
}

fn is_literal_map_pairs(args: &Value) -> bool {
    let Value::List { items, tail: None } = args else {
        return false;
    };
    items.iter().all(|item| match item {
        Value::Tuple(pair) if pair.len() == 2 => {
            is_quoted_literal(&pair[0]) && is_quoted_literal(&pair[1])
        }
        _ => false,
    })
}

fn is_literal_struct_name(name: &Value) -> bool {
    match name {
        Value::Atom(_) => true,
        Value::Tuple(parts) if parts.len() == 3 => match &parts[0] {
            Value::Atom(h) if h == "__aliases__" => is_literal_alias(&parts[2]),
            Value::Atom(h) if h == "__MODULE__" => matches!(&parts[2], Value::Atom(_)),
            _ => false,
        },
        _ => false,
    }
}

fn is_literal_alias(args: &Value) -> bool {
    let Value::List { items, tail: None } = args else {
        return false;
    };
    items.iter().enumerate().all(|(idx, item)| match item {
        Value::Atom(_) => true,
        Value::Tuple(parts) if idx == 0 && parts.len() == 3 => {
            matches!(&parts[0], Value::Atom(h) if h == "__MODULE__")
                && matches!(&parts[2], Value::Atom(_))
        }
        _ => false,
    })
}

fn macro_underscore(bytes: &[u8]) -> Evaluated<Value> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return unsupported("Macro.underscore/1 on non-UTF-8 binary");
    };
    let mut out = String::with_capacity(text.len() + 4);
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == '.' {
            out.push('/');
            continue;
        }
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        if c.is_ascii_uppercase() {
            let need_underscore = match prev {
                None | Some('.' | '/' | '_' | '-') => false,
                Some(p) if p.is_ascii_lowercase() || p.is_ascii_digit() => true,
                Some(p) if p.is_ascii_uppercase() => next.is_some_and(|n| n.is_ascii_lowercase()),
                _ => false,
            };
            if need_underscore {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    Ok(Value::Binary(out.into_bytes()))
}

fn macro_camelize(bytes: &[u8]) -> Evaluated<Value> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return unsupported("Macro.camelize/1 on non-UTF-8 binary");
    };
    let mut out = String::with_capacity(text.len());
    let mut upper = true;
    for c in text.chars() {
        if c == '_' {
            upper = true;
        } else if c == '/' {
            out.push('.');
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    Ok(Value::Binary(out.into_bytes()))
}
