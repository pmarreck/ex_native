Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.BinaryDevice do
  @moduledoc false

  def file_write(device, data) do
    bytes =
      try do
        :erlang.iolist_to_binary(data)
      rescue
        ArgumentError -> :badarg
      end

    case bytes do
      binary when is_binary(binary) ->
        output = :unicode.characters_to_binary(binary, :latin1, :utf8)
        write_utf8(device, output)

      :badarg ->
        {:error, :badarg}
    end
  end

  defp write_utf8(:standard_io, output) when is_binary(output), do: IO.write(:stdio, output)
  defp write_utf8(:standard_error, output) when is_binary(output), do: IO.write(:stderr, output)
  defp write_utf8(_device, _output), do: {:error, :arguments}
end

defmodule ExNative.Std.IO do
  import Kernel, except: [or: 2]
  import ExNative.Frontend.KernelConditionals, only: [or: 2]

  @moduledoc false

  def binwrite(data), do: binwrite(:standard_io, data)

  def binwrite(device, data) when is_binary(data) or is_list(data) do
    case ExNative.Native.BinaryDevice.file_write(standard_device(device), data) do
      :ok -> :ok
      {:error, :badarg} -> :erlang.error(:badarg)
      {:error, :arguments} -> :erlang.error(:arguments)
    end
  end

  defp standard_device(:stdio), do: :standard_io
  defp standard_device(:stderr), do: :standard_error
  defp standard_device(device), do: device
end
