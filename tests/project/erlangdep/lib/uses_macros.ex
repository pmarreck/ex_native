# A project macro, whose code runs when the project compiles; the frontend
# names its module in a note.
defmodule MyMacros do
  defmacro twice(x), do: quote(do: unquote(x) * 2)
end

defmodule UsesMacros do
  require MyMacros
  def run, do: IO.inspect(MyMacros.twice(21))
end
