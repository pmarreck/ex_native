defmodule ExNative.Std.IO.ANSI do
  @moduledoc false

  def enabled?, do: Application.get_env(:elixir, :ansi_enabled, false)
  def syntax_colors, do: Application.fetch_env!(:elixir, :ansi_syntax_colors)

  # Select Graphic Rendition parameters. The aliases share the same control bytes.
  attributes = [
    reset: 0, bright: 1, faint: 2, italic: 3, underline: 4, blink_slow: 5,
    blink_rapid: 6, inverse: 7, reverse: 7, conceal: 8, crossed_out: 9,
    primary_font: 10, normal: 22, not_italic: 23, no_underline: 24, blink_off: 25,
    inverse_off: 27, reverse_off: 27, reveal: 28, not_crossed_out: 29,
    default_color: 39, default_background: 49, framed: 51, encircled: 52,
    overlined: 53, not_framed_encircled: 54, not_overlined: 55
  ]

  fonts = for index <- 1..9, do: {:"font_#{index}", 10 + index}

  colors =
    [:black, :red, :green, :yellow, :blue, :magenta, :cyan, :white]
    |> Enum.with_index()
    |> Enum.flat_map(fn {color, index} ->
      [
        {color, 30 + index}, {:"light_#{color}", 90 + index},
        {:"#{color}_background", 40 + index}, {:"light_#{color}_background", 100 + index}
      ]
    end)

  for {name, parameter} <- attributes ++ fonts ++ colors do
    bytes = <<27, ?[, Integer.to_string(parameter)::binary, ?m>>
    def unquote(name)(), do: unquote(bytes)
  end

  def clear, do: "\e[2J"
  def clear_line, do: "\e[2K"
  def home, do: "\e[H"

  defguardp between(value, minimum, maximum)
            when :erlang.andalso(is_integer(value),
                   :erlang.andalso(value >= minimum, value <= maximum))

  def color(index) when between(index, 0, 255), do: palette("38", index)
  def color_background(index) when between(index, 0, 255), do: palette("48", index)

  def color(red, green, blue)
      when :erlang.andalso(between(red, 0, 5),
             :erlang.andalso(between(green, 0, 5), between(blue, 0, 5))),
      do: color(palette_index(red, green, blue))

  def color_background(red, green, blue)
      when :erlang.andalso(between(red, 0, 5),
             :erlang.andalso(between(green, 0, 5), between(blue, 0, 5))),
      do: color_background(palette_index(red, green, blue))

  defp palette_index(red, green, blue), do: 16 + 36 * red + 6 * green + blue

  defp palette(mode, index),
    do: <<27, ?[, mode::binary, ";5;", Integer.to_string(index)::binary, ?m>>

  def cursor(row, column)
      when :erlang.andalso(:erlang.andalso(is_integer(row), row >= 0),
             :erlang.andalso(is_integer(column), column >= 0)),
      do: <<27, ?[, Integer.to_string(row)::binary, ?;, Integer.to_string(column)::binary, ?H>>

  for {name, direction} <- [cursor_up: ?A, cursor_down: ?B, cursor_right: ?C, cursor_left: ?D] do
    def unquote(name)(), do: unquote(name)(1)

    def unquote(name)(count) when :erlang.andalso(is_integer(count), count >= 1),
      do: <<27, ?[, Integer.to_string(count)::binary, unquote(direction)>>
  end

  # A single control contributes an improper list with a binary tail,
  # even for the first element. Text remains an ordinary list element.
  def format_fragment(name, enabled) when is_atom(name) do
    bytes = sequence(name)
    case enabled do
      true -> [[] | bytes]
      false -> []
    end
  end

  def format_fragment(text, _enabled) when :erlang.orelse(is_binary(text), is_integer(text)),
    do: [[], text]

  for {name, parameter} <- attributes ++ fonts ++ colors do
    bytes = <<27, ?[, Integer.to_string(parameter)::binary, ?m>>
    defp sequence(unquote(name)), do: unquote(bytes)
  end

  defp sequence(:clear), do: clear()
  defp sequence(:clear_line), do: clear_line()
  defp sequence(:home), do: home()

  defp sequence(other) do
    message = <<"invalid ANSI sequence specification: ", Kernel.inspect(other)::binary>>
    :erlang.error(%ArgumentError{message: message})
  end
end
