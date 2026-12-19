defmodule AppDefaults do
  use Application
  @impl true
  def start(_, _), do: {:error, :standalone}
end

defmodule AppOverrides do
  use Application
  @impl true
  def start(_, _), do: {:error, :standalone}
  @impl true
  def stop(state), do: {super(state), state}
end

defmodule AppClient do
  def run do
    IO.inspect(AppDefaults.stop(:first))
    IO.inspect(AppOverrides.stop(:second))
    IO.inspect(AppOverrides.start(:normal, []))
  end
end
