defmodule Capture.Left do
  def run, do: "left"
end

defmodule Capture.Right do
  def run, do: "right"
end

defmodule Capture do
  def main do
    module =
      case System.get_env("EXN_CALLBACK") do
        "left" -> Capture.Left
        "right" -> Capture.Right
        _ -> Capture.Absent
      end

    callback =
      case :erlang.function_exported(module, :run, 0) do
        true -> :erlang.make_fun(module, :run, 0)
        _ -> :missing
      end

    case callback do
      :missing -> IO.puts("missing")
      fun when is_function(fun, 0) -> IO.puts(fun.())
      _ -> IO.puts("invalid")
    end
  end
end

# Capture.main cannot select this module even though it also exports run/0.
# Its result has an incompatible type for the IO.puts call above.
defmodule NestedOptions do
  defp options do
    case System.get_env("EXN_CHOICE") do
      "number" -> %{level: 3, name: :second}
      _ -> %{type: :first}
    end
  end

  def run do
    updated = Map.put(options(), :enabled, true)
    merged = Map.merge(%{mode: :normal}, updated)
    capture = :erlang.make_fun(:logger_std_h, :adding_handler, 1)
    IO.inspect({merged, capture}, custom_options: [sort_maps: true], width: :infinity)
    IO.inspect(:erlang.make_fun(:thing, :"two words", 0))
  end

  defp key, do: String.to_atom(System.get_env("EXN_KEY", "enabled"))

  def computed_put, do: IO.inspect(Map.put(options(), key(), true))
  def computed_merge, do: IO.inspect(Map.merge(%{key() => :normal}, options()))
  def struct_tag, do: IO.inspect(Map.put(options(), :__struct__, NestedOptions))
end
