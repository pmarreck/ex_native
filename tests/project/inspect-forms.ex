defmodule InspectForms.Id do
  defstruct id: 0, name: "n", tag: :t, ratio: 0.5, on: true, secret: "hidden-marker"

  defimpl Inspect do
    def inspect(v, _opts), do: "#Id<#{v.id}, #{v.name}, #{v.tag}, #{v.ratio}>"
  end
end

defmodule InspectForms.Flag do
  defstruct id: 0, on: true, kind: nil

  defimpl Inspect do
    def inspect(v, _opts) do
      state = if v.id > 2, do: "high", else: "low"
      kind = if v.kind == nil, do: "none", else: "#{v.kind}"
      other = if not is_atom(v.on), do: "?", else: "#{v.on}"
      "#Flag<" <> state <> " " <> kind <> " " <> other <> ">"
    end
  end
end

defmodule InspectForms do
  def run do
    for v <- [%InspectForms.Id{}, %InspectForms.Id{id: -7, name: "é, {", ratio: 1.0e30}] do
      IO.puts(inspect(v))
      IO.puts(inspect([v]))
      show(v)
    end

    for v <- [
          %InspectForms.Flag{},
          %InspectForms.Flag{id: 3, on: false, kind: "k"},
          %InspectForms.Flag{id: 2, kind: "z", on: "s"}
        ] do
      IO.inspect({v, 1})
      show(%{v: v})
    end
  end

  defp show(value) do
    :none = value
  rescue
    e in MatchError -> IO.puts(Exception.message(e))
  end
end
