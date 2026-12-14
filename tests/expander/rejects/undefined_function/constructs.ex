# Rejected: undefined local calls inside each construct, which Elixir's
# type checker visits in the order the code runs: a match's value, a
# case's subject before its clauses, a cond's condition before its branch,
# try's else before its rescue and its after last, a comprehension's
# generators and filters, then its reduce before its body.
defmodule ExpanderRejectUndefinedConstructs do
  def run(x) do
    y = match_missing(x)

    case case_missing(y) do
      z -> clause_missing(z)
    end

    cond do
      cond_missing() -> branch_missing()
    end

    try do
      try_missing()
    rescue
      _ -> rescue_missing()
    else
      v -> else_missing(v)
    after
      after_missing()
    end

    for i <- gen_missing(), filter_missing(i), reduce: reduce_missing() do
      acc -> fold_missing(acc, i)
    end

    fn a -> fn_missing(a) end
    <<bits_missing()::binary>>

    receive do
      m -> receive_missing(m)
    after
      timeout_missing() -> after_body_missing()
    end
  end
end
