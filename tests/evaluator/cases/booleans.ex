# Kernel's boolean macros, which expand to case and to :erlang.andalso and
# :erlang.orelse, whose right side runs only when the left does not decide.
defmodule EvalCase.Booleans do
  def run do
    yes = id(true)
    no = id(false)

    [
      yes and no,
      no and raise("never runs"),
      yes or raise("never runs"),
      no or :right_as_is,
      yes && :and_value,
      nil && raise("never runs"),
      nil || :or_value,
      !nil,
      !0,
      if(yes, do: :then, else: :else),
      if(nil, do: :then),
      unless(no, do: :unless),
      id(2) in [1, 2],
      id(:c) in [:a, :b]
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.BadBool do
  def run, do: id(1) and true

  defp id(x), do: x
end

defmodule EvalCase.BadBoolOr do
  def run, do: id(:x) or true

  defp id(x), do: x
end

defmodule EvalCase.GuardFails do
  def run, do: {pick(1), pick(:a), pick(%{})}

  defp pick(x) when x and true, do: :boolean
  defp pick(x) when is_atom(x) or is_map(x), do: :atom_or_map
  defp pick(_), do: :other
end
