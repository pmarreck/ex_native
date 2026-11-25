defmodule ExNativeEtfAtomWorker do
  @compile {:no_warn_undefined, ExNative.ETF}

  def main, do: ExNative.ETF.serve_atom([:start, :é, :""], &respond/1)

  defp respond(:start), do: :ready
  defp respond(:é), do: :done
  defp respond(:""), do: :empty
end
