//! Lower Config.config/2 and /3. Stage every argument in source order
//! before routing any value, including when the application is computed.
use super::{Script, Term, call, choices, list, literal, tuple};
use std::collections::BTreeSet;

// Distinct keyword keys can be merged one at a time, in source order.
// This keeps nested options out of the scalar argument to the recursive
// merge callback. With duplicate keys, Keyword.merge/3 consumes successive
// entries from the left, so the right side must stay intact.
fn separate_fields<'a>(locals: &choices::Locals, value: &'a Term) -> Option<&'a [Term]> {
    let fields = list(value)?;
    let mut names = BTreeSet::new();
    let mut nested = false;
    let mut other = false;
    for field in fields {
        let [Term::Atom(name), item] = tuple(field) else {
            return None;
        };
        // A finite atom choice may be a module receiver. Keep that
        // field in the original tagged literal. A sequence of merges
        // can erase the association between its name and its type.
        let flag =
            matches!(item, Term::Atom(value) if matches!(value.as_str(), "true" | "false" | "nil"));
        if !names.insert(name) || (!flag && choices::keys(locals, item).is_some()) {
            return None;
        }
        if list(item).is_some() {
            nested = true;
        } else {
            other = true;
        }
    }
    (nested && other).then_some(fields)
}

impl Script {
    pub(super) fn config(&mut self, app: &Term, rest: &[Term], meta: &Term) -> Result<(), String> {
        let apps = choices::keys(&self.locals, app)
            .ok_or("configuration application is not a literal atom or a finite choice of atoms")?;
        choices::invalidate(&mut self.locals, app);

        let mut bindings = Vec::new();
        let mut inputs = Vec::new();
        let mut stage = |script: &mut Self, expr: &Term| {
            let local = script.fresh(meta);
            bindings.push(local.clone());
            inputs.push(expr.clone());
            local
        };
        let selected_app = literal(app).is_none().then(|| stage(self, app));
        let mut pairs = Vec::new();
        match rest {
            [key, value] => {
                let keys = choices::keys(&self.locals, key)
                    .ok_or("configuration key is not literal or a finite choice of atoms")?;
                choices::invalidate(&mut self.locals, key);
                let same =
                    choices::variable(app).is_some_and(|name| choices::variable(key) == Some(name));
                let selected = literal(key).is_none().then(|| stage(self, key));
                pairs.push((keys, selected, same, value));
            }
            [opts] => {
                let mut seen = BTreeSet::new();
                for pair in list(opts).ok_or("expected literal keyword options")? {
                    let [Term::Atom(key), value] = tuple(pair) else {
                        return Err("expected a keyword pair".into());
                    };
                    if !seen.insert(key) {
                        return Err(format!("repeated configuration key {key}"));
                    }
                    pairs.push((BTreeSet::from([key.clone()]), None, false, value));
                }
            }
            _ => return Err("invalid config arity".into()),
        }
        let mut routes = Vec::new();
        for (keys, selected_key, same, value) in pairs {
            choices::invalidate(&mut self.locals, value);
            if selected_app.is_none()
                && selected_key.is_none()
                && let (Some(app), Some(key)) = (apps.first(), keys.first())
                && let Some(fields) = separate_fields(&self.locals, value)
            {
                // Preserve a single assignment for receiver proofs. Stage
                // every field in the same tuple before running any merge.
                let entry = (app.clone(), key.clone());
                choices::record(
                    &self.locals,
                    &mut self.boot,
                    vec![app.clone(), key.clone()],
                    value,
                );
                for field in fields {
                    let single = Term::list(vec![field.clone()]);
                    let input = stage(self, &Term::list(vec![single]));
                    self.merge_write(entry.clone(), input);
                }
                continue;
            }
            let input = stage(self, &Term::list(vec![value.clone()]));
            for app in &apps {
                for key in &keys {
                    // A single local cannot choose two different atoms in
                    // the same call. Do not invent a receiver at (a, b).
                    if same && app != key {
                        continue;
                    }
                    let first = self.boot.len();
                    choices::record(
                        &self.locals,
                        &mut self.boot,
                        vec![app.clone(), key.clone()],
                        value,
                    );
                    if apps.len() > 1 || keys.len() > 1 {
                        for write in &mut self.boot[first..] {
                            write.optional = true;
                        }
                    }
                    let mut guard = None;
                    for (selector, name) in [(&selected_app, app), (&selected_key, key)] {
                        if let Some(local) = selector {
                            let test = call("==", vec![local.clone(), Term::atom(name)]);
                            guard = Some(match guard {
                                Some(prior) => call("and", vec![prior, test]),
                                None => test,
                            });
                        }
                    }
                    let entry = (app.clone(), key.clone());
                    if let Some(condition) = guard {
                        let branch = Term::keywords(vec![
                            ("do", input.clone()),
                            ("else", Term::list(vec![])),
                        ]);
                        let local = self.bind(entry, meta);
                        routes.push(call("=", vec![local, call("if", vec![condition, branch])]));
                    } else {
                        self.merge_write(entry, input.clone());
                    }
                }
            }
        }
        if !inputs.is_empty() {
            self.steps.push(Term::call(
                Term::atom("="),
                meta.clone(),
                Term::list(vec![call("{}", bindings), call("{}", inputs)]),
            ));
        }
        self.steps.extend(routes);
        Ok(())
    }
}
