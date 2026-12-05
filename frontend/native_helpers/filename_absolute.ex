defmodule ExNative.Std.Erlang.Filename do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :filename_absolute_name, 2}}

  def absname(name) do
    {:ok, directory} = :file.get_cwd()
    absname(name, directory)
  end

  def absname(name, base) when is_binary(name), do: binary_absname(name, base)

  def absname(name, base) when is_binary(base) do
    case name do
      atom when is_atom(atom) -> atom_with_binary_base(:erlang.atom_to_binary(atom), base)
      _ -> binary_absname(name, base)
    end
  end

  def absname(name, base), do: list_absname(name, base)

  defp atom_with_binary_base(name, base) do
    case Path.type(name) do
      :absolute -> list_absname(name, "")
      :relative -> binary_absname(name, base)
      :volumerelative ->
        case name do
          <<_drive, ?:, _rest::binary>> -> list_absname(name, "")
          _ -> binary_absname(name, base)
        end
    end
  end

  defp list_absname(name, base) do
    case :unicode.characters_to_list(binary_absname(name, base)) do
      characters when is_list(characters) -> characters
    end
  end

  defp binary_absname(name, base) do
    :exnative_bif.filename_absolute_name(to_binary(name), to_binary(base))
  end

  defp to_binary(name) when is_binary(name), do: name
  defp to_binary(name) when is_atom(name), do: :erlang.atom_to_binary(name)

  defp to_binary(name) when is_list(name) do
    characters = :lists.reverse(filename_characters(name, []))

    case :unicode.characters_to_binary(characters) do
      binary when is_binary(binary) -> binary
      _ -> :erlang.error(:badarg)
    end
  end

  defp filename_characters([], tail), do: tail

  defp filename_characters([head | rest], tail) do
    filename_characters(rest, filename_characters(head, tail))
  end

  defp filename_characters(atom, tail) when is_atom(atom) do
    :lists.reverse(:erlang.atom_to_list(atom), tail)
  end

  defp filename_characters(leaf, tail), do: [leaf | tail]
end
