defmodule Injected.Layouts do
  def render, do: "layout"
end

defmodule Injected.Helpers do
  defmacro __using__(which) when is_atom(which), do: apply(__MODULE__, which, [])

  def live_view do
    quote do
      unquote(html_helpers())
      def generated, do: Layouts.render()
    end
  end

  defp html_helpers do
    quote do
      alias Injected.Layouts
    end
  end
end

defmodule Injected.Shadow.Layouts do
  def render, do: "shadow"
end

defmodule Injected.Empty do
  defmacro __using__([]), do: quote(do: :ok)
end

defmodule Injected.Entry do
  use Injected.Empty
  use Injected.Helpers, :live_view
  defp forward(module), do: module.render()

  defp original, do: Layouts.render()
  defp callback, do: forward(Layouts)
  defp equal, do: Layouts == :"Elixir.Injected.Layouts"
  alias Injected.Shadow.Layouts

  def main do
    IO.puts(Layouts.render())
    IO.puts(original())
    IO.puts(callback())
    IO.puts(generated())
    IO.inspect(equal())
  end
end
