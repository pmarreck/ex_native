defmodule NativeApplyUpper do
  def render(text, repeat), do: String.duplicate(text, repeat)
end

defmodule NativeApplyLower do
  def render(text, repeat), do: {text, repeat}
end

defmodule NativeApplyPrivate do
  def self_test, do: render("private", 1)
  defp render(text, repeat), do: {text, repeat}
end

defmodule NativeDynamicModuleApply do
  def main do
    [choice] = System.argv()
    module = select(choice)
    IO.inspect(NativeApplyPrivate.self_test())
    public_call(module)
    erlang =
      case choice do
        "upper" -> :erlang
        _ -> MissingApplyModule
      end
    bif_call(erlang)
    IO.puts("completed")
  end

  def runtime_code do
    [source] = System.argv()
    module = select_runtime_module(source)
    apply(module, :eval_string, [source])
  end

  defp select_runtime_module("alternate"), do: MissingApplyModule
  defp select_runtime_module(_source), do: Code

  defp public_call(module) do
    try do
      IO.inspect(apply(receiver(module), :render, [argument("é", "text"), argument(3, "repeat")]))
    rescue
      UndefinedFunctionError -> IO.puts("undefined render")
    end
  end

  defp bif_call(module) do
    try do
      IO.inspect(:erlang.apply(module, :byte_size, ["é"]))
    rescue
      UndefinedFunctionError -> IO.puts("undefined byte_size")
    end
  end

  defp receiver(module) do
    IO.puts("receiver")
    module
  end

  defp argument(value, marker) do
    IO.puts(marker)
    value
  end

  defp select("upper"), do: NativeApplyUpper
  defp select("lower"), do: NativeApplyLower
  defp select("private"), do: NativeApplyPrivate
  defp select("absent"), do: MissingApplyModule
end
