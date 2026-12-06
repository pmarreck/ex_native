defmodule NativeAnsiSequences do
  def configured do
    IO.inspect(IO.ANSI.enabled?())
    IO.inspect(IO.ANSI.syntax_colors())
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    IO.inspect(IO.ANSI.enabled?())
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    IO.inspect(IO.ANSI.enabled?())
  end

  def parameterized do
    IO.inspect(IO.ANSI.color(0))
    IO.inspect(IO.ANSI.color(42))
    IO.inspect(IO.ANSI.color(255))
    IO.inspect(IO.ANSI.color(0, 0, 0))
    IO.inspect(IO.ANSI.color(5, 5, 5))
    IO.inspect(IO.ANSI.color(2, 3, 4))
    IO.inspect(IO.ANSI.color_background(0))
    IO.inspect(IO.ANSI.color_background(42))
    IO.inspect(IO.ANSI.color_background(255))
    IO.inspect(IO.ANSI.color_background(0, 0, 0))
    IO.inspect(IO.ANSI.color_background(5, 5, 5))
    IO.inspect(IO.ANSI.color_background(4, 3, 2))
    IO.inspect(IO.ANSI.cursor(0, 0))
    IO.inspect(IO.ANSI.cursor(10, 32))
    IO.inspect(IO.ANSI.cursor_up(3))
    IO.inspect(IO.ANSI.cursor_down(5))
    IO.inspect(IO.ANSI.cursor_left(99))
    IO.inspect(IO.ANSI.cursor_right(2))
    failure(fn -> IO.ANSI.color(-1) end)
    failure(fn -> IO.ANSI.color_background(256) end)
    failure(fn -> IO.ANSI.color(0, 6, 0) end)
    failure(fn -> IO.ANSI.color_background(0, 0, -1) end)
    failure(fn -> IO.ANSI.cursor(-1, 2) end)
    failure(fn -> IO.ANSI.cursor_left(0) end)
  end

  defp failure(operation) do
    try do
      IO.inspect(operation.())
    catch
      :error, reason -> IO.inspect(reason)
    end
  end
end
