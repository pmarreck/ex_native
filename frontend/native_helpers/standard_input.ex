Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Io do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_line, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.StandardInput, :read_chars, 2}}

  def get_line(prompt), do: get_line(:standard_io, prompt)

  def get_line(:standard_io, prompt) do
    ExNative.Native.StandardInput.read_line(prompt_bytes(prompt))
  end

  def get_line(:standard_error, prompt), do: {:error, {:request, {:get_line, :unicode, prompt}}}
  def get_line(device, _prompt) when is_atom(device), do: {:error, :arguments}

  def get_chars(prompt, count), do: get_chars(:standard_io, prompt, count)

  def get_chars(device, prompt, count) when is_integer(count) and count >= 0 do
    case device do
      :standard_io -> ExNative.Native.StandardInput.read_chars(prompt_bytes(prompt), count)
      :standard_error -> {:error, {:request, {:get_chars, :unicode, prompt, count}}}
      name when is_atom(name) -> {:error, :arguments}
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
