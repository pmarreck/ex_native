Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.IoOutput do
  import Kernel, except: [or: 2]
  import ExNative.Frontend.KernelConditionals, only: [or: 2]
  alias ExNative.Native.IoRequest

  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :io_input_device, 1}}
  @compile {:no_warn_undefined, {:exnative_bif, :host_put_chars, 2}}

  def put_chars(text), do: put_chars(:standard_io, text)

  def put_chars(device, text) when is_atom(device) or is_pid(device) do
    case :exnative_bif.io_input_device(device) do
      :standard_io -> :exnative_bif.host_put_chars(:standard_io, text)
      :standard_error -> :exnative_bif.host_put_chars(:standard_error, text)
      pid when is_pid(pid) ->
        checked_reply(IoRequest.request(pid, {:put_chars, :unicode, characters(text)}))

      _ -> :erlang.error(:badarg)
    end
  end

  defp checked_reply({:error, {:no_translation, _, _}}), do: :erlang.error(:no_translation)
  defp checked_reply({:error, :calling_self}), do: :erlang.error(:calling_self)
  defp checked_reply({:error, :terminated}), do: :erlang.error(:terminated)
  defp checked_reply({:error, _reason}), do: :erlang.error(:badarg)
  defp checked_reply(result), do: result

  defp characters(text) when is_list(text) do
    case :unicode.characters_to_binary(text) do
      encoded when is_binary(encoded) -> encoded
      _ -> text
    end
  catch
    :error, _reason -> text
  end

  defp characters(text), do: text
end
