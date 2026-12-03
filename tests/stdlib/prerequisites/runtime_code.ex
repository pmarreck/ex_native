defmodule RuntimeCodeMacroFixture do
  defmacro constant do
    {value, []} = Code.eval_string("6 * 7")
    value
  end
end

defmodule RuntimeCodeFixture do
  require RuntimeCodeMacroFixture

  def build_time, do: IO.inspect(RuntimeCodeMacroFixture.constant())
  def evaluate, do: Code.eval_string("6 * 7")
  def apply_eval, do: apply(Code, :eval_quoted, [42])
  def load, do: :code.load_binary(:runtime_fixture, ~c"runtime_fixture.beam", <<>>)
  def require_at_runtime, do: Code.require_file("runtime_fixture.exs")
end
