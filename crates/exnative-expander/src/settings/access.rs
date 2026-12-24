//! Application.compile_env accepts an atom or a nonempty key path.
//! A nil leaf is a value. A lookup inside nil is missing.
use super::Settings;
use exnative_eval::{Evaluated, Value, error, order::exactly_equal, unsupported};

impl Settings {
    pub(super) fn fetch(&self, app: &str, key: &Value) -> Evaluated<Option<Value>> {
        let (first, rest): (&str, &[Value]) = match key {
            Value::Atom(name) => (name, &[]),
            Value::List { items, tail: None } => {
                let [Value::Atom(name), rest @ ..] = items.as_slice() else {
                    return error(Value::atom("function_clause"));
                };
                (name, rest)
            }
            _ => return error(Value::atom("function_clause")),
        };
        let key = (app.to_owned(), first.to_owned());
        let writes = self.writes.borrow();
        let mut current = writes.get(&key).or_else(|| self.configured.get(&key));
        for key in rest {
            current = match current {
                None => return Ok(None),
                Some(Value::Atom(name)) if name == "nil" => return Ok(None),
                Some(Value::Map(entries)) => {
                    if entries
                        .iter()
                        .any(|(k, _)| matches!(k, Value::Atom(name) if name == "__struct__"))
                    {
                        return unsupported("compile_env access through a struct");
                    }
                    entries
                        .iter()
                        .find(|(k, _)| exactly_equal(k, key))
                        .map(|(_, v)| v)
                }
                Some(Value::List { items, tail: None }) => {
                    let Value::Atom(name) = key else {
                        return error(Value::atom("badarg"));
                    };
                    items.iter().find_map(|entry| {
                        let Value::Tuple(fields) = entry else {
                            return None;
                        };
                        let [Value::Atom(k), v] = fields.as_slice() else {
                            return None;
                        };
                        (k == name).then_some(v)
                    })
                }
                _ => return error(Value::atom("function_clause")),
            };
        }
        Ok(current.cloned())
    }
}
