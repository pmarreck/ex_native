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
    parent = self()

    for _ <- 1..4 do
      spawn_link(fn ->
        true = ExNative.Regex.match?(pattern, text)
        churn(64)
        send(parent, :matched)
      end)
    end

    for _ <- 1..4 do
      receive do
        :matched -> :ok
      end
    end

    IO.puts("shared JIT matched")
  end

  defp churn(0), do: :ok
  defp churn(n) do
    digits = Integer.to_string(n)
    handle = ExNative.Regex.jit!(Regex.compile!(<<"^", digits::binary, "$">>))
    true = ExNative.Regex.match?(handle, digits)
    false = ExNative.Regex.match?(handle, "0")
    churn(n - 1)
  end
end
