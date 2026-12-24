defmodule EEx do
  defmacro function_from_file(kind, name, file, args \\ [], options \\ []) do
    quote bind_quoted: [
            kind: kind,
            name: name,
            file: file,
            args: args,
            options: options
          ] do
      compiled = EEx.__compile_file__(file, options, __ENV__.file)
      arg_vars = Enum.map(args, fn
        arg when is_atom(arg) -> {arg, [], nil}
        arg -> arg
      end)

      case kind do
        :def -> def unquote(name)(unquote_splicing(arg_vars)), do: unquote(compiled)
        :defp -> defp unquote(name)(unquote_splicing(arg_vars)), do: unquote(compiled)
      end
    end
  end

  defmacro function_from_string(kind, name, source, args \\ [], options \\ []) do
    quote bind_quoted: [
            kind: kind,
            name: name,
            source: source,
            args: args,
            options: options
          ] do
      compiled = EEx.__compile_string__(source, options, __ENV__.file)
      arg_vars = Enum.map(args, fn
        arg when is_atom(arg) -> {arg, [], nil}
        arg -> arg
      end)

      case kind do
        :def -> def unquote(name)(unquote_splicing(arg_vars)), do: unquote(compiled)
        :defp -> defp unquote(name)(unquote_splicing(arg_vars)), do: unquote(compiled)
      end
    end
  end
end
