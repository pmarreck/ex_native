//! Join a statically selected map field to the corresponding alias in
//! the unexpanded map. Equal-valued siblings are independent occurrences.
use super::{
    BTreeMap, Position, Term, atom, is_true, list, position, remote, source::Arguments, triple,
    tuple, variable,
};

#[derive(Clone, Copy)]
pub(super) struct Field<'a> {
    site: Position,
    key: &'a str,
    pub value: &'a Term,
}

impl Arguments {
    pub(super) fn index_fields(&mut self, site: Position, entries: &[Term]) {
        for pair in entries {
            let [Term::Atom(key), value] = tuple(pair) else {
                continue;
            };
            let field = (site, key.clone());
            self.fields.remove(&field);
            if let Some((op, meta, _)) = triple(value)
                && atom(op) == Some("__aliases__")
                && let Some(alias) = position(meta)
            {
                self.fields.insert(field, alias);
            }
        }
    }

    pub(super) fn field_alias<'a>(&self, field: Field<'a>) -> Option<(Position, &'a str)> {
        let alias = self.fields.get(&(field.site, field.key.into()))?;
        Some((*alias, atom(field.value)?))
    }
}

pub(super) fn project<'a>(
    expr: &'a Term,
    bindings: &BTreeMap<u32, (&'a Term, &'a Term)>,
) -> Option<Field<'a>> {
    // A valid chain follows earlier bindings only. Reject a cycle
    // without limiting the number of literal fields in a projection.
    let mut remaining = bindings.len();
    let mut bound = |value: &'a Term| {
        if let Some((_, rhs)) = variable(value).and_then(|v| bindings.get(&v)) {
            remaining = remaining.checked_sub(1)?;
            Some(*rhs)
        } else {
            Some(value)
        }
    };
    let mut expr = bound(expr)?;
    let mut keys = Vec::new();
    while let Some((map, key)) = projection(expr) {
        keys.push(key);
        expr = bound(map)?;
    }
    let mut selected = None;
    for key in keys.into_iter().rev() {
        let field = lookup(expr, key)?;
        expr = bound(field.value)?;
        selected = Some(field);
    }
    selected
}

fn projection(expr: &Term) -> Option<(&Term, &str)> {
    let (head, meta, args) = triple(expr)?;
    let (receiver, name) = remote(head)?;
    let (map, key) = match (atom(receiver), name, list(args)?) {
        (None, key, []) if is_true(meta, "no_parens") => (receiver, key),
        (Some("Elixir.Map"), "fetch!" | "get", [map, key])
        | (Some("Elixir.Map"), "get", [map, key, _]) => (map, atom(key)?),
        (Some("maps"), "get", [key, map]) | (Some("erlang"), "map_get", [key, map]) => {
            (map, atom(key)?)
        }
        _ => return None,
    };
    Some((map, key))
}

fn lookup<'a>(map: &'a Term, key: &'a str) -> Option<Field<'a>> {
    let (op, meta, entries) = triple(map)?;
    if atom(op) != Some("%{}") || is_true(meta, "generated") {
        return None;
    }
    // An unknown later key could invalidate an earlier write.
    for entry in list(entries)?.iter().rev() {
        let [Term::Atom(candidate), value] = tuple(entry) else {
            return None;
        };
        if candidate == key {
            return Some(Field {
                site: position(meta)?,
                key,
                value,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::super::lower;
    use std::collections::BTreeSet;

    #[test]
    fn ambiguous_or_overwritten_fields_do_not_promote_data() {
        for body in [
            "opts = %{label: Worker}; IO.inspect(opts.label)",
            "opts = %{handler: Worker}; opts = %{handler: :other}; pass(opts.handler)",
            "opts = %{:handler => Worker, k => :other}; pass(opts.handler)",
            "opts = %{handler: Worker}; pass(Map.get(opts, k))",
            "opts = %{handler: Worker, handler: :other}; pass(opts.handler)",
        ] {
            let code = format!(
                "defmodule Demo do\n  def main(k) do\n    {body}\n  end\n  defp pass(m), do: apply(m, :run, [])\nend"
            );
            let compiled = lower("roles.ex", &code, Some(Default::default())).unwrap();
            assert!(compiled.references[0].receivers.is_empty(), "{body}");
        }
    }

    #[test]
    fn projected_aliases_keep_their_own_role() {
        for call in [
            "apply(opts.handler, :run, [])",
            "opts.handler.run()",
            "pass(Map.fetch!(opts, :handler))",
            "pass(Map.get(opts, :handler))",
            "pass(:maps.get(:handler, opts))",
            "pass(:erlang.map_get(:handler, opts))",
            "chosen = opts.handler; pass(chosen)",
            "nested = %{sub: opts}; pass(nested.sub.handler)",
            "pass(Map.get(opts, :handler, Worker))",
            "opts = %{sub: opts}; pass(Map.fetch!(opts.sub, :handler))",
        ] {
            let code = format!(
                "defmodule Demo do\n  def main do\n    opts = %{{label: Worker, handler: Worker}}\n    IO.inspect(opts.label)\n    {call}\n  end\n  defp pass(m), do: apply(m, :run, [])\nend"
            );
            let compiled = lower("roles.ex", &code, Some(Default::default())).unwrap();
            let column = code.lines().nth(2).unwrap().rfind("Worker").unwrap() + 1;
            assert_eq!(
                compiled.references[0].receivers,
                BTreeSet::from([(3, column, "Elixir.Worker".into())]),
                "{call}"
            );
        }
    }
}
