//! Lower Config.config/2 and /3. Stage every argument in source order
//! before routing any value, including when the application is computed.
use super::{Script, Term, call, choices, list, literal, tuple};
use std::collections::BTreeSet;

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
