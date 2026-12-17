defmodule BitKeys do
  def main do
    map = %{<<7::3>> => "three", <<7::4>> => "four", {:key, <<7::3>>} => "nested"}
    %{<<7::3>> => a, <<7::4>> => b, {:key, <<7::3>>} => c} = map
    IO.puts(a)
    IO.puts(b)
    IO.puts(c)
  end
end
