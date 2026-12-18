use super::lower;
use crate::analysis::{FunctionId, Target, analyze};

#[test]
fn nested_case_subjects_are_lowered_once_per_pass() {
    use crate::analysis::CASE_VISITS;
    crate::compiler_stack::with_compiler_stack(|| {
        let visits = |depth| {
            let mut subject = "0".to_owned();
            for _ in 0..depth {
                subject = format!("(case {subject} do _ -> 1 end)");
            }
            let text = format!("defmodule Nest do\n  def main, do: {subject}\nend");
            let source = lower("nest.ex", &text, Some(Default::default())).unwrap();
            CASE_VISITS.set(0);
            analyze(
                &source.functions,
                &source.project,
                FunctionId::new("Nest", "main", 0),
                Target::Native,
            )
            .unwrap();
            CASE_VISITS.get()
        };
        let passes = visits(1);
        assert!(passes > 0);
        assert_eq!(visits(6), 6 * passes);
    });
}

#[test]
fn actor_contracts_distinguish_pids_from_references() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Identities do
  @spec check(pid(), reference()) :: {pid(), reference()}
  def check(p, r), do: {p, r}
  def valid, do: check(self(), make_ref())
  def swapped, do: check(make_ref(), self())
  @spec wrong() :: {pid(), reference()}
  def wrong, do: {self(), self()}
end
"#;
        let source = lower("identities.ex", text, Some(Default::default())).unwrap();
        let entry = |name| {
            analyze(
                &source.functions,
                &source.project,
                FunctionId::new("Identities", name, 0),
                Target::Actor,
            )
        };
        entry("valid").unwrap();
        for name in ["swapped", "wrong"] {
            let error = entry(name).err().expect("wrong process identity type");
            assert_eq!(error.code, "EXN-TYPE-CONTRACT", "{error:?}");
        }
    });
}
