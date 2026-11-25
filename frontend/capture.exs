defmodule ExNative.Frontend.Capture do
  @moduledoc """
  M0 capture of original tokens and compiler-expanded Elixir definitions.
  """

  def compile(source, file) when is_binary(source) and is_binary(file) do
    {result, diagnostics} =
      Code.with_diagnostics(fn ->
        try do
          quoted = Code.string_to_quoted!(source, file: file, columns: true, token_metadata: true)
          {:ok, quoted, Code.compile_quoted(quoted, file)}
        rescue
          error -> {:error, error}
        end
      end)

    case result do
      {:ok, quoted, modules} ->
        {{:ok, %{quoted: quoted, modules: Map.new(modules, &debug_info!/1)}}, diagnostics}

      {:error, error} ->
        {{:error, error}, diagnostics}
    end
  end

  def static_struct(module, modules) do
    with %{struct: declared, definitions: definitions} when is_list(declared) <-
           Map.get_lazy(modules, module, fn -> installed_debug_info(module) end),
         {{:__struct__, 0}, :def, meta, [{_, [], [], {:%{}, _, entries}}]} <-
           List.keyfind(definitions, {:__struct__, 0}, 0),
         Kernel <- meta[:context],
         true <- Keyword.keyword?(entries),
         {^module, fields} <- Keyword.pop(entries, :__struct__) do
      {:ok, fields, Enum.map(declared, & &1.field)}
    else
      _ -> :unavailable
    end
  end

  defp installed_debug_info(module) do
    with path when is_list(path) <- :code.which(module),
         {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} <-
           :beam_lib.chunks(path, [:debug_info]) do
      info
    else
      _ -> nil
    end
  end

  # The Elixir-version-specific boundary. Keep BEAM debug metadata inside this
  # process until it can be normalized into the frontend exchange format.
  defp debug_info!({module, bytecode}) do
    case :beam_lib.chunks(bytecode, [:debug_info]) do
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, typespecs}}]}} ->
        origins = anonymous_origins(bytecode, info.definitions)
        {module, Map.merge(info, %{typespecs: typespecs, anonymous_origins: origins})}

      _other ->
        raise ArgumentError, "missing supported Elixir debug information for #{inspect(module)}"
    end
  end

  defp anonymous_origins(bytecode, definitions) do
    locals =
      case :beam_lib.chunks(bytecode, [:locals]) do
        {:ok, {_, [locals: locals]}} -> locals
        _ -> []
      end

    declared = MapSet.new(definitions, fn {identity, _, _, _} -> identity end)

    origins =
      Enum.reduce(locals, %{}, fn {name, arity}, acc ->
        with false <- MapSet.member?(declared, {name, arity}),
             {parent, source_arity} <- Code.Identifier.extract_anonymous_fun_parent(name),
             {width, ""} <- Integer.parse(source_arity) do
          origin = %{name: Atom.to_string(name), arity: arity}
          Map.update(acc, {parent, width}, [origin], &[origin | &1])
        else
          _ -> acc
        end
      end)

    if Enum.any?(origins, fn {_parent, frames} ->
         length(frames) > length(Enum.uniq_by(frames, & &1.arity))
       end) do
      locations = function_locations(bytecode)

      Map.new(origins, fn {parent, frames} ->
        {parent, Enum.map(frames, fn frame ->
          case Map.fetch(locations, {frame.name, frame.arity}) do
            {:ok, location} -> Map.put(frame, :location, location)
            :error -> frame
          end
        end)}
      end)
    else
      origins
    end
  end

  defp function_locations(bytecode) do
    with {:ok, {module, [{~c"Line", chunk}]}} <- :beam_lib.chunks(bytecode, [~c"Line"]),
         {:ok, lines} <- line_locations(chunk),
         {:beam_file, ^module, _, _, _, code} <- :beam_disasm.file(bytecode) do
      for {:function, name, arity, _, [{:line, index} | _]} <- code,
          {:ok, location} <- [Map.fetch(lines, index)],
          into: %{},
          do: {{Atom.to_string(name), arity}, location}
    else
      _ -> %{}
    end
  end

  # OTP emits the version-zero Line header followed by compactly tagged file
  # switches and line numbers. File index zero has no serialized path.
  defp line_locations(<<0::32, _flags::32, _instructions::32, count::32, files::32, rest::binary>>) do
    with {:ok, lines, rest} <- read_lines(count, rest, 0, []),
         {:ok, files} <- read_line_files(files, rest, []) do
      paths = files |> Enum.with_index(1) |> Map.new(fn {file, index} -> {index, file} end)

      locations =
        for {{file, line}, index} <- Enum.with_index(lines, 1),
            {:ok, path} <- [Map.fetch(paths, file)],
            into: %{},
            do: {index, {path, line}}

      {:ok, locations}
    end
  end

  defp line_locations(_data), do: :error

  defp read_lines(0, rest, _file, lines), do: {:ok, Enum.reverse(lines), rest}

  defp read_lines(count, rest, file, lines) do
    case compact_line_item(rest) do
      {1, line, rest} -> read_lines(count - 1, rest, file, [{file, line} | lines])
      {2, index, rest} -> read_lines(count, rest, index, lines)
      _ -> :error
    end
  end

  defp compact_line_item(<<value::4, 0::1, tag::3, rest::binary>>), do: {tag, value, rest}
  defp compact_line_item(<<value::3, 1::2, tag::3, low, rest::binary>>), do: {tag, value * 256 + low, rest}

  defp compact_line_item(<<size::3, 3::2, tag::3, rest::binary>>) when size < 7 do
    length = size + 2

    case rest do
      <<value::binary-size(^length), rest::binary>> -> {tag, :binary.decode_unsigned(value), rest}
      _ -> :error
    end
  end

  defp compact_line_item(_data), do: :error

  defp read_line_files(0, <<>>, files), do: {:ok, Enum.reverse(files)}

  defp read_line_files(count, <<size::16, name::binary-size(size), rest::binary>>, files) when count > 0 do
    if String.valid?(name), do: read_line_files(count - 1, rest, [Path.expand(name) | files]), else: :error
  end

  defp read_line_files(_count, _data, _files), do: :error
end
