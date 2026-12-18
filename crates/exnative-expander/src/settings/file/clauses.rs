//! Choose a statement body with the ordinary evaluator's match and
//! guard semantics. The body itself may suspend at a configuration import.
use super::{
    ConfigStep, Expanded, Program, Scope, Stop, Term, Value, atom, forms, get, list, triple,
    unsupported,
};

impl Scope {
    pub(super) fn branch(&self, body: &Term) -> Self {
        Self {
            forms: forms(body.clone()),
            env: self.env.clone(),
            state: self.state.clone(),
            bindings: self.bindings.clone(),
        }
    }

    pub(super) fn select(
        &self,
        program: &Program,
        subject: Option<(&Term, &Value)>,
        options: &Term,
        observe: &mut impl FnMut(ConfigStep<'_>),
    ) -> Expanded<Self> {
        let Some(arms) = get(options, "do")
            .and_then(list)
            .filter(|_| list(options).is_some_and(|opts| opts.len() == 1))
        else {
            return unsupported("invalid configuration branch options");
        };
        for arm in arms {
            let Some((op, meta, args)) = triple(arm) else {
                return unsupported("invalid configuration clause");
            };
            let Some([left, body]) = list(args).filter(|_| atom(op) == Some("->")) else {
                return unsupported("invalid configuration clause");
            };
            let Some([condition]) = list(left) else {
                return unsupported("invalid configuration clause head");
            };
            if let Some((source, value)) = subject {
                let (head, state, env) = crate::clauses::head(
                    meta,
                    std::slice::from_ref(condition),
                    self.state.clone(),
                    self.env.clone(),
                )?;
                let bindings = exnative_eval::match_head_in(
                    program,
                    "Elixir.Config",
                    &head,
                    std::slice::from_ref(value),
                    &self.bindings,
                )
                .map_err(|_| Stop::Unsupported("unevaluable configuration case pattern".into()))?;
                if let Some(bindings) = bindings {
                    observe(ConfigStep::Enter);
                    observe(ConfigStep::Pattern(condition, source));
                    return Ok(Self {
                        forms: forms(body.clone()),
                        env,
                        state,
                        bindings,
                    });
                }
            } else {
                let (child, choice) = self.branch(body).eval(
                    program,
                    condition,
                    "an unevaluable configuration cond clause",
                )?;
                if choice.is_truthy() {
                    observe(ConfigStep::Enter);
                    if let Some((op, _, args)) = triple(condition)
                        && atom(op) == Some("=")
                        && let Some([pattern, value]) = list(args)
                    {
                        observe(ConfigStep::Bind(pattern, value));
                    } else {
                        observe(ConfigStep::Expression(condition));
                    }
                    return Ok(child);
                }
            }
        }
        unsupported("no configuration clause matched")
    }
}
