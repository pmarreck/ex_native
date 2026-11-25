defmodule NativeInspectColors do
  def main do
    [word] = System.argv()
    options = [syntax_colors: [atom: :red]]
    aliased = options
    IO.puts(inspect(:hello, aliased))
    options = [syntax_colors: [reset: :cyan]]
    IO.puts(inspect(:hello, options))
    IO.puts(inspect({:x, :y}, syntax_colors: [tuple: :green, reset: :cyan, atom: :red]))
    IO.puts(inspect([], syntax_colors: [list: :green, reset: :cyan]))
    IO.puts(inspect([a: 9999], syntax_colors: [list: :green, atom: :red, number: :blue]))
    IO.puts(inspect([:x, :y], limit: 1, syntax_colors: [list: :green, atom: :red]))
    IO.puts(inspect(%{2 => 3}, syntax_colors: [map: :green, number: :magenta]))
    IO.puts(inspect(%{a: word}, syntax_colors: [map: :green, atom: :red, string: :blue]))
    IO.puts(inspect({true, nil}, syntax_colors: [boolean: :blue, nil: :red]))
    IO.puts(inspect(<<200, 2::3>>, syntax_colors: [binary: :green, number: :yellow]))
    IO.puts(inspect(~c"abc", syntax_colors: [charlist: :green, list: :yellow]))
    IO.puts(inspect({1, 2}, syntax_colors: [number: [:bright, :red], reset: :cyan]))
    IO.puts(inspect({1, 2}, syntax_colors: [number: "<", reset: ">"]))
    IO.puts(inspect({1, 2}, syntax_colors: [number: false, number: :red]))
    IO.puts(inspect({word, :orange, :apple}, pretty: true, width: 12,
      syntax_colors: [tuple: :green, string: :blue, atom: :red]))
    IO.puts(inspect([{:nested, word}, [word, word]], pretty: true, width: 12,
      syntax_colors: [list: :green, string: :blue, tuple: :yellow, atom: :red]))
    IO.puts(inspect(~r/hi/, syntax_colors: [regex: :red]))
  end
end
