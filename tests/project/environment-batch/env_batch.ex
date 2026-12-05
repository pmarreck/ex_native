defmodule EnvBatch do
  def main do
    IO.inspect(:application.set_env([]))
    IO.inspect(Application.put_all_env([]))
    IO.inspect(Application.get_env(:env_batch_unloaded, :active, :absent))
    IO.inspect(:application.get_env(:env_batch_unloaded, :active))
    IO.inspect(:application.set_env(native_env: [greeting: "one"], env_batch_unloaded: [active: true]))
    IO.inspect(:application.get_env(:env_batch_unloaded, :active))
    IO.inspect(Application.get_env(:env_batch_unloaded, :active))
    IO.inspect(:application.get_all_env(:env_batch_unloaded))

    IO.inspect(Application.put_all_env(native_env: [greeting: "two", counter: 28], env_helper: [greeting: "helper"]))
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:env_helper, :greeting))
    IO.inspect(:application.set_env([native_env: [greeting: "three", counter: evaluated_value()]], timeout: :infinity))
    IO.inspect(Application.fetch_env(:native_env, :counter))
    IO.inspect(Application.put_all_env([native_env: [counter: 9]], persistent: false))
    IO.inspect(:application.get_env(:native_env, :counter))
    IO.inspect(Application.fetch_env(:native_env, :greeting))

    IO.inspect(duplicate_key())
    IO.inspect(rescued_duplicate_key())
    IO.inspect(duplicate_app())
    IO.inspect(invalid_application_name())
    IO.inspect(invalid_application_entry())
    IO.inspect(invalid_config_parameters())
    IO.inspect(invalid_parameter_name())
    IO.inspect(invalid_parameter())
    IO.inspect(invalid_distribution())
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:env_batch_unloaded, :incomplete))
    IO.inspect(:application.set_env(:env_batch_unloaded, :counter, 7))
    IO.inspect(:application.get_env(:env_batch_unloaded, :counter))
    IO.inspect(:application.unset_env(:env_batch_unloaded, :counter))
    IO.inspect(:application.get_env(:env_batch_unloaded, :counter))
    IO.inspect(Application.put_env(:env_batch_public, :active, true))
    IO.inspect(:application.get_env(:env_batch_public, :active))
    IO.inspect(Application.delete_env(:env_batch_public, :active))
    IO.inspect(Application.get_env(:env_batch_public, :active))
    IO.puts("complete")
  end

  def actor_main do
    main()
    caller = self()
    worker = spawn(fn ->
      :ok = Application.put_all_env(native_env: [greeting: "actor"], env_batch_unloaded: [active: false])
      send(caller, {:mutated, self()})
    end)

    receive do
      {:mutated, ^worker} -> :ok
    end

    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(:application.get_env(:env_batch_unloaded, :active))
    IO.puts("actor complete")
  end

  defp evaluated_value do
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.puts("evaluated")
    15
  end

  defp duplicate_key do
    Application.put_all_env(native_env: [greeting: "invalid", greeting: evaluated_value()], env_batch_unloaded: [incomplete: true])
  catch
    :error, {:badarg, message} -> message
  end

  defp duplicate_app do
    :application.set_env(native_env: [greeting: "invalid"], env_batch_unloaded: [incomplete: true], env_batch_unloaded: [])
  catch
    :error, {:badarg, message} -> message
  end

  defp rescued_duplicate_key do
    Application.put_all_env(native_env: [greeting: "invalid", greeting: "duplicate"])
  rescue
    error in ArgumentError -> error.message
  end

  defp invalid_application_name do
    :application.set_env([{1, []}])
  catch
    :error, {:badarg, message} -> message
  end

  defp invalid_application_entry do
    :application.set_env([:foo_bar])
  catch
    :error, {:badarg, message} -> message
  end

  defp invalid_config_parameters do
    :application.set_env([{:foo, :bar}])
  catch
    :error, {:badarg, message} -> message
  end

  defp invalid_parameter_name do
    :application.set_env(foo: [{1, 2}])
  catch
    :error, {:badarg, message} -> message
  end

  defp invalid_parameter do
    :application.set_env(foo: [:config])
  catch
    :error, {:badarg, message} -> message
  end

  defp invalid_distribution do
    :application.set_env(kernel: [distributed: :config])
  catch
    :error, {:badarg, message} -> message
  end
end
