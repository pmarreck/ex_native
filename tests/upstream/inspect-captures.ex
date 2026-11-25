defmodule NativeCaptureInspection do
  def main do
    fun =
      case System.argv() do
        ["elixir"] -> &Enum.map/2
        ["erlang"] -> &:lists.map/2
        _ -> &__MODULE__."quoted function"/1
      end

    IO.puts(inspect(fun))
    IO.puts(inspect({:capture, [fun]}, pretty: true, width: 18))
  end

  def unquote(:"quoted function")(value), do: value
end
