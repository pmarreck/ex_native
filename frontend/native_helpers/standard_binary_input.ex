Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.File do
  @moduledoc false
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]
  alias ExNative.Native.IoRequest

  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_binary_line, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_binary_chars, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :io_input_device, 1}}

  def read(device, count)
      when (is_atom(device) or is_pid(device)) and is_integer(count) and count >= 0 do
    reply =
      case :exnative_bif.io_input_device(device) do
        :standard_io -> ExNative.Native.StandardInput.read_binary_chars("", count)
        :standard_error -> {:error, {:request, {:get_chars, :latin1, :"", count}}}
        pid when is_pid(pid) -> IoRequest.request(pid, {:get_chars, :latin1, :"", count})
        _ -> {:error, :arguments}
      end

    file_reply(reply)
  end

  def read(_device, _count), do: {:error, :badarg}

  def read_line(device) when is_atom(device) or is_pid(device) do
    reply =
      case :exnative_bif.io_input_device(device) do
        :standard_io -> ExNative.Native.StandardInput.read_binary_line("")
        :standard_error -> {:error, {:request, {:get_line, :latin1, :""}}}
        pid when is_pid(pid) -> IoRequest.request(pid, {:get_line, :latin1, :""})
        _ -> {:error, :arguments}
      end

    file_reply(reply)
  end

  def read_line(_device), do: {:error, :badarg}

  defp file_reply(data) when is_binary(data) or is_list(data), do: {:ok, data}
  defp file_reply(other), do: other
end
