defmodule ActorMessageFailure do
  defexception [:tag]

  def message(%__MODULE__{tag: tag}) do
    case tag do
      :ready -> "ready"
    end
  end
end

defmodule NativeActorExceptionMessageFailure do
  def main do
    IO.inspect(is_pid(self()))
    report(:ready)
    report(:missing)
    IO.puts("completed")
  end

  defp report(tag) do
    try do
      :erlang.error(%ActorMessageFailure{tag: tag})
    rescue
      error in ActorMessageFailure ->
        IO.inspect(error.tag)
        message = Exception.message(error)
        [description | _frames] = :binary.split(message, ". Stacktrace:\n")
        IO.puts(description)
    end
  end
end
