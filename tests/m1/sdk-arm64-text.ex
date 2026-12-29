defmodule PortableArm64Text do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/^café/u, text))
    IO.puts(Float.to_string(1.25))
  end
end
