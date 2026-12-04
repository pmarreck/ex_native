defmodule EnvEntrypoint do
  def main do
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :missing))
    IO.inspect(Application.get_env(:native_env, :missing, 7))
    IO.inspect(Application.fetch_env(:native_env, :limits))
    IO.inspect(Application.fetch_env(:native_env, :absent))
    IO.inspect(EnvHelper.settings())
    :ok = Application.put_env(:native_env, :greeting, "changed")
    IO.inspect(Application.fetch_env!(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :counter))
    :ok = Application.put_env(:native_env, :counter, 1)
    IO.inspect(Application.get_env(:native_env, :counter))
    IO.inspect(Application.get_env(:native_env, :mode))
    :ok = Application.put_env(:native_env, :mode, 5)
    IO.inspect(Application.get_env(:native_env, :mode))
    IO.inspect(Application.load(:native_env))
    IO.inspect(Application.load(:env_helper))
    IO.inspect(Calendar.get_time_zone_database())
  end

  def missing do
    IO.puts("before")
    Application.fetch_env!(:native_env, :never_set)
  end

  def calendar do
    wall = %NaiveDateTime{calendar: Calendar.ISO, year: 2024, month: 2, day: 29,
      hour: 12, minute: 0, second: 0, microsecond: {0, 0}}

    {:ok, datetime} = DateTime.from_naive(wall, "Fixture/Zone")
    IO.inspect({datetime.utc_offset, datetime.std_offset, datetime.zone_abbr})
    IO.puts("completed")
  end

  def raw do
    IO.inspect(:application.get_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:native_env, :absent))
    IO.inspect(:application.get_env(:not_in_project, :greeting))
    IO.inspect(:application.get_env(:not_in_project, :greeting, :fallback))

    IO.inspect(:application.get_env(:native_env, :greeting, write_greeting("raw")))
    IO.inspect(Application.get_env(:native_env, :greeting, write_greeting("public")))
    IO.inspect(:application.get_env(:native_env, :absent, write_greeting("still evaluated")))
    IO.inspect(:application.get_env(:native_env, :greeting))
  end

  def mutations do
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(:application.unset_env(:native_env, :greeting))
    IO.inspect(Application.fetch_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:native_env, :greeting, :missing))
    IO.inspect(:application.set_env(:native_env, :greeting, nil))
    IO.inspect(Application.fetch_env(:native_env, :greeting))
    IO.inspect(Application.delete_env(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:native_env, :greeting))
    IO.inspect(deleted_message())
    IO.inspect(:application.unset_env(:native_env, :greeting))
    IO.inspect(Application.delete_env(:native_env, :never_set))
    IO.inspect(:application.unset_env(:native_env, :mode))
    IO.inspect(Application.get_env(:native_env, :mode, :removed))
    IO.inspect(:application.set_env(:native_env, :greeting, 27))
    IO.inspect(Application.fetch_env!(:native_env, :greeting))
  end

  def actor_mutations do
    mutations()
    caller = self()
    worker = spawn(fn ->
      :ok = Application.delete_env(:native_env, :greeting)
      :ok = :application.set_env(:native_env, :counter, 16)
      send(caller, {:mutated, self()})
    end)

    receive do
      {:mutated, ^worker} -> :ok
    end

    IO.inspect(Application.fetch_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:native_env, :counter))
  end

  def snapshots do
    Application.load(:native_env)
    before = Application.get_all_env(:native_env)
    IO.inspect(sort_keys(before))
    IO.inspect(Enum.any?(before, fn entry -> entry === {:greeting, "hello"} end))
    IO.inspect(Enum.any?(before, fn entry -> entry === {:counter, nil} end))
    :ok = :application.set_env(:native_env, :counter, nil)
    :ok = Application.delete_env(:native_env, :greeting)
    after_write = :application.get_all_env(:native_env)
    IO.inspect(sort_keys(after_write))
    IO.inspect(Enum.any?(after_write, fn entry -> entry === {:counter, nil} end))
    {:ok, raw_env} = :application.get_key(:native_env, :env)
    IO.inspect(sort_keys(raw_env))
    {:ok, properties} = :application.get_all_key(:native_env)
    IO.inspect(Enum.map(properties, fn {key, _value} -> key end))
    IO.inspect(Enum.any?(properties, fn
      {:env, env} when is_list(env) -> Enum.any?(env, fn entry -> entry === {:counter, nil} end)
      _ -> false
    end))
    IO.inspect(Application.spec(:native_env))
    IO.inspect(Application.spec(:missing_application))
    IO.inspect(:application.get_all_key(:missing_application))
    IO.inspect(:application.get_key(:missing_application, :env))
    IO.inspect(Application.get_all_env(:missing_application))
    IO.inspect(:application.get_all_env(:missing_application))
  end

  defp sort_keys(values), do: Enum.sort(Enum.map(values, fn {key, _value} -> key end))

  defp deleted_message do
    Application.fetch_env!(:native_env, :greeting)
  rescue
    error in ArgumentError -> error.message
  end

  defp write_greeting(value) do
    :ok = Application.put_env(:native_env, :greeting, value)
    :fallback
  end
end
