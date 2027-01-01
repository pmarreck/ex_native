defmodule BinaryCopy do
  def main do
    copy = &:binary.copy/1
    source = :binary.copy(<<255, 0, 3, 128>>, 4096)
    part = binary_part(source, 5, 9)
    IO.inspect({copy.(""), :binary.copy(part), :binary.copy(part, 1)})
    IO.inspect({:binary.copy(part, 0), :binary.copy("a", 3), copy.(input())})
    IO.inspect(:binary.copy(<<0::1, 32::7>>))

    attempt(:wrong)
    attempt(<<1::1>>)
    attempt(if System.argv() == [], do: :wrong, else: "ok")
    attempt(if System.argv() == [], do: "ok", else: :wrong)
    frame(:wrong)
    frame(<<1::1>>)
  end

  def input do
    IO.puts("once")
    <<0, 254>>
  end

  def attempt(value) do
    IO.inspect(:binary.copy(value))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  def frame(value) do
    :binary.copy(value)
  rescue
    ArgumentError ->
      [{mod, name, args, _} | _] = __STACKTRACE__
      IO.inspect({mod, name, args})
  end
end
