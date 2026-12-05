defmodule ExNative.Std.Erlang.Filelib do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :wildcard_file_names, 2}}

  def wildcard(pattern) when is_list(pattern), do: wildcard(pattern, :file)

  def wildcard(pattern, selector) when is_list(pattern) do
    case :exnative_bif.wildcard_file_names(pattern, selector) do
      {:ok, names} -> names
      :empty_pattern -> :erlang.error({:badmatch, []})
      :missing_delimiter -> :erlang.error({:badpattern, :missing_delimiter})
      {:nested, prefix, arms} -> :erlang.error({:case_clause, prefix ++ [{:alt, arms}]})
      :invalid_selector -> :erlang.error(:function_clause)
      :invalid_pattern -> :erlang.error(:badarg)
      :undefined_module -> :erlang.error(:undef)
    end
  end
end

defmodule ExNative.Std.Path do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :path_absolute_name, 2}}
  @compile {:no_warn_undefined, {ExNative.Native.UnicodeError, :finish, 1}}

  def wildcard(glob), do: wildcard(glob, [])

  def wildcard(glob, options) when is_list(options) do
    selector =
      case :lists.keyfind(:match_dot, 1, options) do
        false -> Path.Wildcard
        {:match_dot, false} -> Path.Wildcard
        {:match_dot, nil} -> Path.Wildcard
        {:match_dot, _} -> :file
      end

    converted = ExNative.Native.UnicodeError.finish(:unicode.characters_to_list(glob))

    case :lists.member(0, converted) do
      false -> Enum.map(:filelib.wildcard(converted, selector), &encode_filename/1)
      true ->
        :erlang.error(%ArgumentError{
          message: :erlang.iolist_to_binary([
            "cannot execute Path.wildcard/2 for path with null byte, got: ",
            inspect(glob)
          ])
        })
    end
  end

  defp encode_filename(name) do
    case :unicode.characters_to_binary(name) do
      binary when is_binary(binary) -> binary
    end
  end

  def safe_relative(path), do: safe_relative(path, File.cwd!())

  def safe_relative(path, directory) do
    case :filelib.safe_relative_path(IO.chardata_to_string(path), directory) do
      :unsafe -> :error
      name when is_binary(name) -> {:ok, name}
      name when is_list(name) -> {:ok, IO.chardata_to_string(name)}
    end
  end

  def safe_relative_to(path, directory), do: safe_relative(path, directory)

  def absname(name), do: absname(name, fn -> File.cwd!() end)

  def absname(name, base) do
    path = IO.chardata_to_string(name)

    case Path.type(path) do
      :absolute -> :exnative_bif.path_absolute_name(path, "")
      _ ->
        case base_path(base) do
          directory when is_binary(directory) -> :exnative_bif.path_absolute_name(path, directory)
        end
    end
  end

  defp base_path(base) when is_function(base, 0), do: IO.chardata_to_string(base.())
  defp base_path(base), do: IO.chardata_to_string(base)

  def expand(path), do: expand_absolute(absname(expand_home(path)))

  def expand(path, base) do
    name = expand_home(path)
    directory = expand_home(base)
    expand_absolute(absname(absname(name, directory)))
  end

  defp expand_home(path) do
    case IO.chardata_to_string(path) do
      "~" -> System.user_home!()
      <<"~/", _rest::binary>> = name -> splice_home(name)
      <<"~\\", _rest::binary>> = name ->
        case :os.type() do
          {:win32, _} -> splice_home(name)
          _ -> name
        end
      name -> name
    end
  end

  defp splice_home(<<"~", tail::binary>>) do
    :erlang.iolist_to_binary([System.user_home!(), tail])
  end

  defp expand_absolute(path) do
    [root | parts] = :binary.split(path, "/", [:global])
    suffix = normalize_components(parts, [], [], :rooted)
    :erlang.iolist_to_binary([root, "/", :lists.join("/", suffix)])
  end

  def relative_to(path, base), do: relative_to(path, base, [])

  def relative_to(path, base, opts) when is_list(opts) do
    path_parts = Path.split(path)
    base_parts = Path.split(base)
    {os, _} = :os.type()

    force =
      case :lists.keyfind(:force, 1, opts) do
        false -> false
        {:force, force} -> force
      end

    case {rooted?(path_parts, os), rooted?(base_parts, os)} do
      {true, true} -> between_roots(root_components(path_parts), root_components(base_parts), force)
      {false, false} -> between_relative(relative_components(path_parts), relative_components(base_parts))
      _ -> join_components(relative_components(path_parts))
    end
  end

  def relative_to_cwd(path), do: relative_to_cwd(path, [])

  def relative_to_cwd(path, opts) when is_list(opts) do
    case :file.get_cwd() do
      {:ok, base} -> relative_to(path, IO.chardata_to_string(base), opts)
      _ -> IO.chardata_to_string(path)
    end
  end

  defp rooted?(["//" | _parts], :win32), do: true
  defp rooted?([<<_drive, ":/">> | _parts], :win32), do: true
  defp rooted?(_parts, :win32), do: false
  defp rooted?(["/" | _parts], _os), do: true
  defp rooted?(_parts, _os), do: false

  defp root_components([root | parts]) do
    [root | normalize_components(parts, [], [], :rooted)]
  end

  defp relative_components(parts) do
    case normalize_components(parts, [], [], :relative) do
      [] -> ["."]
      normalized -> normalized
    end
  end

  defp normalize_components([], kept, parents, _mode) do
    :lists.reverse(parents, :lists.reverse(kept))
  end

  defp normalize_components(["." | parts], kept, parents, mode) do
    normalize_components(parts, kept, parents, mode)
  end

  defp normalize_components([".." | parts], [_ | kept], parents, mode) do
    normalize_components(parts, kept, parents, mode)
  end

  defp normalize_components([".." | parts], [], parents, :relative) do
    normalize_components(parts, [], [".." | parents], :relative)
  end

  defp normalize_components([".." | parts], [], parents, :rooted) do
    normalize_components(parts, [], parents, :rooted)
  end

  defp normalize_components([part | parts], kept, parents, mode) do
    normalize_components(parts, [part | kept], parents, mode)
  end

  defp between_roots(path, base, true) do
    case unmatched_components(path, base) do
      {^path, _} -> join_components(path)
      {parts, up} -> render_relative(parts, up)
    end
  end

  defp between_roots(path, base, false) do
    case unmatched_components(path, base) do
      {[], []} -> "."
      {parts, []} -> join_components(parts)
      _ -> join_components(path)
    end
  end

  defp between_roots(_path, _base, force), do: :erlang.error({:case_clause, force})

  defp between_relative(["."], _base), do: "."
  defp between_relative(path, ["."]), do: join_components(path)

  defp between_relative(path, base) do
    case unmatched_components(path, base) do
      {[], [_ | _]} -> join_components([])
      {parts, up} -> render_relative(parts, up)
    end
  end

  defp unmatched_components([name | path], [name | base]),
    do: unmatched_components(path, base)

  defp unmatched_components(path, base), do: {path, base}

  defp render_relative([], []), do: "."
  defp render_relative(parts, []), do: join_components(parts)
  defp render_relative(parts, [_ | up]), do: render_relative([".." | parts], up)

  defp join_components([]), do: :erlang.apply(Path, :join, [[]])
  defp join_components([first | rest]) when is_binary(first), do: join_components(rest, first)

  defp join_components([], path), do: path

  defp join_components([part | rest], path) when is_binary(part) do
    join_components(rest, Path.join(path, part))
  end
end
