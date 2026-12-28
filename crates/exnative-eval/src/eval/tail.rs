//! A local tail call replaces the current activation. Never cross a
//! handler or cleanup boundary, or treat an argument as a tail position.
use super::{Evaluated, Frame, NOT_YET, Term, Value, atom, list, triple};

pub(crate) enum Step {
    Done(Value),
    Local(String, Vec<Value>),
}

impl From<Value> for Step {
    fn from(value: Value) -> Self {
        Self::Done(value)
    }
}

impl Frame<'_> {
    pub(crate) fn tail(&mut self, mut term: &Term) -> Evaluated<Step> {
        while let Some((head, _, args)) = triple(term)
            && let (Some(name), Some(args)) = (atom(head), list(args))
        {
            match (name, args) {
                ("__block__", [initial @ .., last]) => {
                    for form in initial {
                        self.expr(form)?;
                    }
                    term = last;
                }
                ("case", [subject, options]) => {
                    let value = self.expr(subject)?;
                    term = self.case_body(&value, options)?;
                }
                ("cond", [options]) => term = self.cond_body(options)?,
                (
                    "__block__" | "=" | "{}" | "%{}" | "%" | "try" | "with" | "for" | "<<>>" | "fn"
                    | "super" | "&",
                    _,
                ) => break,
                _ if self.module.starts_with("Elixir.")
                    && !NOT_YET.contains(&name)
                    && self.program.defines(&self.module, name, args.len()) =>
                {
                    let values = self.all(args)?;
                    if let Some(answer) = self.program.host_call(&self.module, name, &values) {
                        return answer.map(Step::Done);
                    }
                    return Ok(Step::Local(name.to_owned(), values));
                }
                _ => break,
            }
        }
        self.expr(term).map(Step::Done)
    }
}
