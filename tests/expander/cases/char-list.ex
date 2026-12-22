defmodule CharListProbe do
  def convert(value), do: to_char_list(value)
  def run do
    IO.inspect({convert("λ"), Kernel.to_char_list("ok"), to_charlist("ok")})
  end
end
