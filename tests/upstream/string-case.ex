defmodule NativeStringCase do
  def main do
    for text <- System.argv() ++ [<<255, ?a, 224, ?I, 0x307::utf8, 192, ?z>>, "AΣ" <> <<255>> <> "ΣA"] do
      IO.puts(inspect(String.upcase(text)))
      IO.puts(inspect(String.upcase(text, :ascii)))
      IO.puts(inspect(String.upcase(text, :turkic)))
      IO.puts(inspect(String.downcase(text)))
      IO.puts(inspect(String.downcase(text, :ascii)))
      IO.puts(inspect(String.downcase(text, :turkic)))
      IO.puts(inspect(String.downcase(text, :greek)))
    end
  end

  def ascii do
    [text] = System.argv()
    IO.puts(String.upcase(text, :ascii))
    IO.puts(String.downcase(text, :ascii))
  end
end
