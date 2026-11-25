defmodule ExNativeEtfTermWorker do
  @compile {:no_warn_undefined, ExNative.ETF}
  @input {:tuple, [{:atom, [:transform]}, {:map, :binary, {:list, :integer}}, :binary]}

  def main, do: ExNative.ETF.serve_term(@input, &respond/1)

  defp respond({:transform, groups, label}) do
    if map_size(groups) == 0 do
      {:empty, label}
    else
      updated = Map.new(groups, fn {key, values} -> {key, Enum.map(values, &(&1 + 1))} end)
      {:result, updated, label, {map_size(groups), []}}
    end
  end
end
