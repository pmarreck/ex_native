Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Io do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]
  alias ExNative.Native.IoRequest

  @moduledoc false
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_line, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_chars, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :io_input_device, 1}}
  @compile {:no_warn_undefined, {:exnative_bif, :stdio_is_terminal, 1}}

  def getopts, do: getopts(:standard_io)

  def setopts(options), do: setopts(:standard_io, options)
  def setopts(device, options), do: request(device, {:setopts, options})

  def requests(messages), do: requests(:standard_io, messages)

  # Send one message to the device so other callers cannot interleave
  # requests. Convert output and flatten nested batches before sending.
  def requests(device, messages) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      pid when is_pid(pid) ->
        prepared = Enum.reverse(prepare_batch(messages, []))
        IoRequest.request(pid, {:requests, prepared})
      _ -> {:error, :arguments}
    end
  end

  # @big_o {"function":"Erlang.Io.prepare_batch/2","id":"request_list","n":"request cells including nested batches","work":"list cells visited excluding character conversion","model":"O(n)"}
  # Join the accumulator shapes before the recursive call so each
  # message kind shares the same traversal of the remaining requests.
  defp prepare_batch([], acc), do: acc
  defp prepare_batch([message | rest], acc) do
    next =
      case message do
        {:requests, nested} -> prepare_batch(nested, acc)
        :nl -> [{:put_chars, :unicode, <<"\n">>} | acc]
        _ -> [prepare_request(message) | acc]
      end
    prepare_batch(rest, next)
  end

  def request(message), do: request(:standard_io, message)

  def request(device, message) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      pid when is_pid(pid) -> IoRequest.request(pid, prepare_request(message))
      _ -> {:error, :arguments}
    end
  end

  defp prepare_request({:put_chars, encoding, chars} = request) when is_list(chars) do
    case :unicode.characters_to_binary(chars, encoding) do
      bytes when is_binary(bytes) -> {:put_chars, encoding, bytes}
      _ -> request
    end
  rescue
    ArgumentError -> request
  end

  defp prepare_request(message), do: message

  def getopts(device) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> standard_options()
      :standard_error -> [encoding: :unicode, onlcr: false, log: :none]
      pid when is_pid(pid) -> IoRequest.request(pid, :getopts)
      _ -> {:error, :arguments}
    end
  end

  defp standard_options do
    stdout = :exnative_bif.stdio_is_terminal(:stdout)

    [
      expand_fun: false,
      echo: false,
      line_history: false,
      log: :none,
      binary: true,
      encoding: :unicode,
      terminal: stdout,
      stdout: stdout,
      stderr: :exnative_bif.stdio_is_terminal(:stderr),
      stdin: :exnative_bif.stdio_is_terminal(:stdin)
    ]
  end

  def get_password(device), do: request(device, {:get_password, :unicode})

  def get_line(prompt), do: get_line(:standard_io, prompt)

  def get_line(device, prompt) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> ExNative.Native.StandardInput.read_line(prompt_bytes(prompt))
      :standard_error -> {:error, {:request, {:get_line, :unicode, prompt}}}
      pid when is_pid(pid) -> IoRequest.request(pid, {:get_line, :unicode, prompt})
      _ -> {:error, :arguments}
    end
  end

  def get_chars(prompt, count), do: get_chars(:standard_io, prompt, count)

  def get_chars(device, prompt, count)
      when (is_atom(device) or is_pid(device)) and is_integer(count) and count >= 0 do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> ExNative.Native.StandardInput.read_chars(prompt_bytes(prompt), count)
      :standard_error -> {:error, {:request, {:get_chars, :unicode, prompt, count}}}
      pid when is_pid(pid) -> IoRequest.request(pid, {:get_chars, :unicode, prompt, count})
      _ -> {:error, :arguments}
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

defmodule ExNative.Native.IoRequest do
  @moduledoc false

  def file(device, message) do
    reference = Process.monitor(device)
    send(device, {:file_request, self(), reference, message})

    receive do
      {:file_reply, ^reference, reply} ->
        Process.demonitor(reference, [:flush])
        reply

      {:DOWN, ^reference, :process, ^device, _reason} ->
        {:error, :terminated}
    end
  end

  def request(device, message) do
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
end
