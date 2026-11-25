defmodule NativeUnreachedActor do
  def main do
    owner = self()

    spawn(fn ->
      text = "café"
      parts = String.graphemes(text)
      matched = Regex.match?(~r/é/u, text)
      send(owner, {:unused, parts, matched, 1180591620717411303424})
    end)

    receive do
      {:unused, _, true, value} -> IO.puts(value)
    end
  end
end
