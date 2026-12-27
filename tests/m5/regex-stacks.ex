defmodule NativeRegexStacks do
  # Native code raises the errors of regexes itself. Their stacks have the
  # frames of the library, with the files and lines of the pinned version.
  def main do
    limited()
    compiled()
  end

  def limited do
    seen(fn -> {:ok, long() =~ ~r/(*LIMIT_MATCH=1)(a+)+$/} end)
    seen(fn -> {:ok, Regex.match?(~r/(*LIMIT_MATCH=1)(a+)+$/, long())} end)
    seen(fn -> {:ok, String.match?(long(), ~r/(*LIMIT_MATCH=1)(a+)+$/)} end)
    seen(fn -> {:ok, Regex.run(~r/(*LIMIT_MATCH=1)(a+)+$/, long()) == nil} end)
    seen(fn -> {:ok, Regex.run(~r/(*LIMIT_MATCH=1)(a+)+$/, long(), capture: :first) == nil} end)
    seen(fn -> {:ok, Regex.scan(~r/(*LIMIT_MATCH=1)(a+)+$/, long()) == []} end)
    seen(fn -> {:ok, Regex.named_captures(~r/(*LIMIT_MATCH=1)(?<x>a+)+$/, long()) == nil} end)
    seen(fn -> {:ok, Regex.split(~r/(*LIMIT_MATCH=1)(a+)+$/, long()) == []} end)
    seen(fn -> {:ok, String.split(long(), ~r/(*LIMIT_MATCH=1)(a+)+$/) == []} end)
    seen(fn -> {:ok, Regex.replace(~r/(*LIMIT_MATCH=1)(a+)+$/, long(), "") == ""} end)
    seen(fn -> {:ok, String.replace(long(), ~r/(*LIMIT_MATCH=1)(a+)+$/, "") == ""} end)
    seen(fn -> {:ok, Regex.replace(~r/(*LIMIT_MATCH=1)(a+)+$/, long(), fn _ -> "" end) == ""} end)
    :ok
  end

  def compiled do
    seen(fn -> {:ok, Regex.compile!(source()).source == ""} end)
    seen(fn -> {:ok, Regex.compile!(source(), "i").source == ""} end)
    :ok
  end

  def long, do: "b " <> String.duplicate("a", 60) <> "c"
  def source, do: List.first(System.argv(), "(")

  def seen(fun) do
    IO.inspect(fun.())
  rescue
    error in [SystemLimitError, Regex.CompileError] ->
      IO.inspect(error.__struct__)
      show(__STACKTRACE__)
  end

  defp show([]), do: IO.puts("end")

  defp show([{NativeRegexStacks, name, 0, _} | _]) when name in [:limited, :compiled],
    do: IO.puts("end")

  # The file of this module depends on where the program was compiled.
  defp show([{NativeRegexStacks, name, arity, location} | rest]) do
    IO.inspect({name, arity, Keyword.get(location, :line)})
    show(rest)
  end

  defp show([frame | rest]) do
    IO.inspect(frame)
    show(rest)
  end
end
