defmodule SdkJit do
  # Depth one rejects this capture in the interpreter. A working handle
  # alone cannot show that the target actually ran machine code.
  def depth do
    [text] = System.argv()
    {:ok, pattern} = ExNative.Regex.jit(~r/(*LIMIT_DEPTH=1)^(a)+$/)
    true = ExNative.Regex.match?(pattern, text)
    {pattern, text}
  end

  def main do
    {pattern, text} = depth()
    unicode = ExNative.Regex.jit!(~r/^é.a+$/iu)
    true = ExNative.Regex.match?(unicode, <<"É🍊", text::binary>>)
    false = ExNative.Regex.match?(unicode, <<"E🍊", text::binary>>)
    parent = self()
    # Queue a nonmatching message first, independent of worker scheduling.
    send(parent, {:matched, 0, -1})

    for index <- 1..4 do
      spawn_link(fn ->
        true = self() != parent
        true = ExNative.Regex.match?(pattern, text)
        send(parent, {:matched, index, churn(64, 0)})
      end)
    end

    sums =
      for index <- 1..4 do
        receive do
          {:matched, ^index, sum} -> sum
        end
      end

    receive do
      {:matched, 0, -1} -> :ok
    end

    IO.inspect(sums)
    IO.puts("shared JIT matched")
  end

  defp churn(0, sum), do: sum
  defp churn(n, sum) do
    digits = Integer.to_string(n)
    handle = ExNative.Regex.jit!(Regex.compile!(<<"^", digits::binary, "$">>))
    true = ExNative.Regex.match?(handle, digits)
    false = ExNative.Regex.match?(handle, "0")
    # A pattern and subject made from the same bad digits can agree.
    expected = n == 64
    ^expected = ExNative.Regex.match?(handle, "64")
    churn(n - 1, sum + n)
  end
end
