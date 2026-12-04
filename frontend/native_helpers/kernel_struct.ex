defmodule ExNative.Std.Kernel do
  @moduledoc false
  import Kernel, except: [struct!: 1, struct!: 2]
  @compile {:no_warn_undefined, :exnative_bif}

  def struct!(target), do: struct!(target, [])

  def struct!(module, fields) when is_atom(module) do
    :exnative_bif.validate_struct_result(module.__struct__(fields), module)
  end

  def struct!(entry, fields) when is_map(entry) do
    struct(entry, fields, &replace_field/2)
  end

  defp struct(%_{} = entry, fields, replace), do: Enum.reduce(fields, entry, replace)

  defp replace_field({key, value}, entry), do: :exnative_bif.update_struct_field(key, value, entry)
end

defmodule ExNative.Native.StructConstructor do
  @moduledoc false

  def construct(fields, defaults, _module, []) do
    Enum.reduce(fields, defaults, fn {key, value}, entry -> %{entry | key => value} end)
  end

  def construct(fields, defaults, module, required) do
    {entry, remaining} = Enum.reduce(fields, {defaults, required}, &update_required/2)

    case remaining do
      [] ->
        entry

      keys ->
        message =
          <<"the following keys must also be given when building struct ",
            Kernel.inspect(module)::binary, ": ", Kernel.inspect(keys)::binary>>

        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp update_required({key, value}, {entry, remaining}) do
    {%{entry | key => value}, List.delete(remaining, key)}
  end
end
