defmodule M0.Outer do
  def transform(value), do: {:outer, value}
end

defmodule M0.Inner do
  def transform(value), do: {:inner, value}
  def imported(value), do: {:imported, value}
end

defmodule M0.Macros do
  defmacro hygienic(value) do
    quote do
      local = unquote(value)
      {:macro, local}
    end
  end

  defmacro generate do
    quote do
      def generated(value), do: {:generated, value}
    end
  end
end

defmodule M0.Lexical do
  require M0.Macros
  alias M0.Outer, as: Selected
  @value 17

  M0.Macros.generate()

  def sample(value \\ @value) do
    local = value
    outer = Selected.transform(local)

    inner =
      case local do
        argument ->
          alias M0.Inner, as: Selected
          import M0.Inner, only: [imported: 1]
          {Selected.transform(argument), imported(argument)}
      end

    {outer, inner, M0.Macros.hygienic(42), local, generated(local), helper(local)}
  end

  defp helper(value), do: {:private, value}
end
