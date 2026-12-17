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
