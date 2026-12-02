defmodule MapPathContract do
  def main do
    original = %{left: %{value: 2, spare: 7}, right: %{value: 4, spare: 9}}
    updated = update_in(original.left.value, fn previous ->
      IO.inspect({:callback, previous})
      previous + original.right.spare
    end)
    show({original, updated})
    changed = put_in(updated.right.value, value())
    show({updated, changed})
    show(put_in(original.left.value, "changed"))
    check_missing(original)
    check_missing_leaf(original)
    check_error(original)
    check_intermediate(original)
    check_callback_construction(original)
  end

  defp show(value), do: IO.inspect(value, custom_options: [sort_maps: true])

  defp value do
    IO.puts("evaluate replacement")
    42
  end

  defp check_missing(original) do
    update_in(original.missing.value, fn _ -> :erlang.error(:callback_should_not_run) end)
  rescue
    error in KeyError -> show({:missing_parent, error.key, error.term})
  end

  defp check_missing_leaf(original) do
    update_in(original.left.missing, fn _ -> :erlang.error(:callback_should_not_run) end)
  rescue
    error in KeyError -> show({:missing_leaf, error.key, error.term})
  end

  defp check_error(original) do
    update_in(original.left.value, fn _ -> :erlang.error(ArgumentError.exception("callback failed")) end)
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp check_intermediate(original) do
    changed = Map.update!(original, :left, fn left ->
      Map.update!(left, :value, fn value -> value + left.spare end)
    end)
    show({original, changed})
  end

  defp check_callback_construction(original) do
    Map.update!(original, :missing, fn entry ->
      Map.update!(entry, :value, make_callback())
    end)
  rescue
    error in KeyError -> IO.inspect({:missing_before_callback, error.key})
  end

  defp make_callback do
    IO.puts("construct callback")
    fn previous -> previous + 1 end
  end
end
