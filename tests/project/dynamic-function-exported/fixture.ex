defmodule NativePublicExport do
  def exported(value), do: value
end

defmodule NativePrivateExport do
  def call(value), do: exported(value)
  defp exported(value), do: value
end

defmodule NativeDynamicFunctionExported do
  def main do
    :ready = NativePublicExport.exported(:ready)
    :ready = NativePrivateExport.call(:ready)
    [name] = System.argv()
    module = selected_module(name)
    IO.inspect(:erlang.function_exported(module, :exported, 1))
    IO.inspect(Kernel.function_exported?(module, :exported, 1))
    IO.inspect(:erlang.function_exported(module, :is_atom, 1))
    IO.inspect(:erlang.function_exported(module, :exported, 256))
    IO.inspect(:erlang.function_exported(module, :exported, -1))
    IO.puts("completed")
  end

  defp selected_module("public"), do: NativePublicExport
  defp selected_module("private"), do: NativePrivateExport
  defp selected_module("missing"), do: NativeMissingExport
  defp selected_module("erlang"), do: :erlang
end
