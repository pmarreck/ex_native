defmodule ExNative.Native.SendFile do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :send_file, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :send_file, 4}}

  def sendfile(name, socket) do
    case path(name) do
      path when is_binary(path) -> :exnative_bif.send_file(path, socket)
      _ -> {:error, :badarg}
    end
  end

  # OTP uses the size of a chunk only where the system cannot send a file, but
  # looks at it in any case.
  def sendfile(file, socket, offset, bytes, options)
      when is_integer(offset) and is_integer(bytes) do
    case valid_options?(options) do
      true -> :exnative_bif.send_file(file, socket, offset, bytes)
      _ -> {:error, :badarg}
    end
  end

  def sendfile(_file, _socket, _offset, _bytes, _options), do: {:error, :badarg}

  # What is no file.
  def refuse(_path, _socket), do: {:error, :badarg}
  def refuse(_file, _socket, _offset, _bytes), do: {:error, :badarg}

  # The first option with this name counts, as in :proplists.
  defp valid_options?([{:chunk_size, size} | _]), do: is_integer(size)
  defp valid_options?([:chunk_size | _]), do: false
  defp valid_options?([{:chunk_size} | _]), do: true
  defp valid_options?([{:chunk_size, _, _} | _]), do: true
  defp valid_options?([_ | options]), do: valid_options?(options)
  defp valid_options?([]), do: true
  defp valid_options?(_), do: false

  # A string is the name as it is. An atom or a list of any depth has the
  # characters of the name, but no strings.
  defp path(name) when is_binary(name), do: name
  defp path(name) when is_atom(name), do: Atom.to_string(name)

  defp path(name) when is_list(name) do
    :unicode.characters_to_binary(characters(name, []))
  catch
    :badarg -> :badarg
  end

  defp path(_), do: :badarg

  defp characters([head | tail], rest), do: characters(head, characters(tail, rest))
  defp characters([], rest), do: rest
  defp characters(name, rest) when is_atom(name), do: :erlang.atom_to_list(name) ++ rest
  defp characters(code, rest) when is_integer(code), do: [code | rest]
  defp characters(_, _), do: throw(:badarg)
end
