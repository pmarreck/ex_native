Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.File do
  @moduledoc false
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_binary_line, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_binary_chars, 2}}

  def read(:standard_io, count) when is_integer(count) and count >= 0 do
    file_reply(ExNative.Native.StandardInput.read_binary_chars("", count))
  end

  def read(:standard_error, count) when is_integer(count) and count >= 0 do
    {:error, {:request, {:get_chars, :latin1, :"", count}}}
  end

  def read(device, count) when is_atom(device) and is_integer(count) and count >= 0 do
    {:error, :arguments}
  end

  def read(device, _count) when is_atom(device), do: {:error, :badarg}

  def read_line(:standard_io) do
    file_reply(ExNative.Native.StandardInput.read_binary_line(""))
  end

  def read_line(:standard_error), do: {:error, {:request, {:get_line, :latin1, :""}}}
  def read_line(device) when is_atom(device), do: {:error, :arguments}

  defp file_reply(data) when is_binary(data), do: {:ok, data}
  defp file_reply(other), do: other
end
