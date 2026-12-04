Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Io do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_line, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_chars, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :io_input_device, 1}}

  def get_line(prompt), do: get_line(:standard_io, prompt)

  def get_line(device, prompt) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> ExNative.Native.StandardInput.read_line(prompt_bytes(prompt))
      :standard_error -> {:error, {:request, {:get_line, :unicode, prompt}}}
      pid when is_pid(pid) -> request(pid, {:get_line, :unicode, prompt})
      _ -> {:error, :arguments}
    end
  end

  def get_chars(prompt, count), do: get_chars(:standard_io, prompt, count)

  def get_chars(device, prompt, count)
      when (is_atom(device) or is_pid(device)) and is_integer(count) and count >= 0 do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> ExNative.Native.StandardInput.read_chars(prompt_bytes(prompt), count)
      :standard_error -> {:error, {:request, {:get_chars, :unicode, prompt, count}}}
      pid when is_pid(pid) -> request(pid, {:get_chars, :unicode, prompt, count})
      _ -> {:error, :arguments}
    end
  end

  defp request(device, message) do
    caller = self()

    case device === caller do
      true -> {:error, :calling_self}
      false -> request_reply(device, caller, message)
    end
  end

  defp request_reply(device, caller, message) do
    reference = Process.monitor(device)
    send(device, {:io_request, caller, reference, message})

    receive do
      {:io_reply, ^reference, reply} ->
        Process.demonitor(reference, [:flush])
        reply

      {:DOWN, ^reference, :process, ^device, _reason} ->
        receive do
          {:EXIT, ^device, _reason} -> :ok
        after
          0 -> :ok
        end

        {:error, :terminated}
    end
  end

  defp prompt_bytes(binary) when is_binary(binary), do: binary
  defp prompt_bytes(atom) when is_atom(atom), do: :erlang.atom_to_binary(atom, :utf8)

  defp prompt_bytes(list) when is_list(list) do
    case :unicode.characters_to_binary(list) do
      binary when is_binary(binary) -> binary
      _ -> "???"
    end
  end

  defp prompt_bytes(term), do: inspect(term)
end
