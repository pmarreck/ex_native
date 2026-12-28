defmodule EmptyService do
end

defmodule WorkingService do
  def validate_dependency, do: :ok
end

defmodule BrokenService do
  def validate_dependency, do: :error
end

defmodule ModuleQueries do
  defp source(module) do
    IO.puts("checked")
    module
  end

  defp validate(adapter) do
    with {:module, _} <- Code.ensure_compiled(adapter),
         true <- function_exported?(adapter, :validate_dependency, 0),
         :ok <- adapter.validate_dependency() do
      :validated
    else
      false -> :skipped
      {:error, :nofile} -> :missing
      :error -> :rejected
    end
  end

  def main do
    IO.inspect(Code.ensure_loaded(EmptyService))
    IO.inspect(Code.ensure_loaded?(Logger))
    for module <- [Logger, :logger, :crypto, :gen_statem, :digraph, :zlib, :erl_parse, :elixir, :logger_std_h, :httpc] do
      IO.inspect({module, Code.ensure_loaded?(module)})
    end
    IO.inspect(Code.ensure_loaded(:WorkingService))
    IO.inspect(Code.ensure_compiled(source(WorkingService)))
    for module <- [WorkingService, BrokenService, EmptyService, AbsentService, :lists, nil] do
      IO.inspect({Code.ensure_loaded(module), Code.ensure_loaded?(module), validate(module)})
    end
    IO.puts("completed")
  end
end
