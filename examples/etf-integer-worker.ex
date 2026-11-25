defmodule ExNativeEtfIntegerWorker do
  @compile {:no_warn_undefined, ExNative.ETF}

  def main, do: ExNative.ETF.serve_integer(&advance/1)
  defp advance(value), do: value + 1
end
