defmodule ExNative.Frontend.StaticMapPaths do
  @moduledoc false

  defmacro update_in(path, updater) do
    update(path, updater)
  end

  defmacro put_in(path, value) do
    updater = quote do: fn _previous -> unquote(value) end
    update(path, updater)
  end

  defp update(path, updater) do
    case decompose(path, []) do
      {root, [_ | _] = keys} -> descend(root, keys, updater)
      _ -> raise ArgumentError, "expected a dot-access map path"
    end
  end

  defp decompose({{:., _, [parent, key]}, metadata, []} = access, keys)
       when is_atom(key) do
    case Keyword.get(metadata, :no_parens, false) do
      true -> decompose(parent, [key | keys])
      false -> {access, keys}
    end
  end

  defp decompose(root, keys), do: {root, keys}

  defp descend(parent, [key], updater) do
    quote do
      Map.update!(unquote(parent), unquote(key), unquote(updater))
    end
  end

  defp descend(parent, [key | rest], updater) do
    quote do
      Map.update!(unquote(parent), unquote(key), fn child ->
        unquote(descend(quote(do: child), rest, updater))
      end)
    end
  end
end
