defmodule PortableTargets do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/^café$/u, text))
    IO.puts(Float.to_string(:math.sqrt(1.5625)))
  end
end
