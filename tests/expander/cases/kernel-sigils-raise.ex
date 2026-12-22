# Kernel's sigils and raise as ExNative's own Kernel runs them: ~c and
# ~w of plain text, ~w with each modifier, raise of a string, an
# interpolated string, a concatenation, a module and a variable, and
# raise of a module with a message, a variable and a keyword list.
defmodule ExpanderCase.KernelSigilsRaise do
  def sigils, do: {~c"abc", ~c"héllo", ~w(a b  c), ~w(x y)a, ~w(p q)c, ~w(s t)s, ~w()}

  def words(x), do: {~w(a #{x}), ~w(#{x} b)s, ~w(c #{x})a, ~w(#{x} d)c}
  def raise_message, do: raise("boom")
  def raise_interpolated(x), do: raise("bad #{x}")
  def raise_concatenated(x), do: raise(x <> "!")
  def raise_module, do: raise(ArgumentError)
  def raise_variable(error), do: raise(error)
  def raise_with, do: raise(ArgumentError, "bad")
  def raise_with_variable(message), do: raise(ArgumentError, message)
  def raise_with_keywords, do: raise(KeyError, key: :k, term: %{})

  # Both forms preserve an explicit stack expression. The compiler also
  # exposes the current stack directly in a rescue clause.
  def reraised(error, stack), do: reraise(error, stack)
  def reraised_text(stack), do: reraise("again", stack)
  def reraised_string(x, stack), do: reraise("bad #{x}", stack)
  def reraised_module(stack), do: reraise(ArgumentError, stack)
  def reraised_struct(stack), do: reraise(%RuntimeError{message: "fail"}, stack)
  def reraised_keywords(stack), do: reraise(ArgumentError, [message: "changed"], stack)
  def reraised_current do
    raise "original"
  rescue
    error in RuntimeError -> reraise error, __STACKTRACE__
  end
end
