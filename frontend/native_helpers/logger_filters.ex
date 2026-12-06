defmodule ExNative.Std.Erlang.LoggerFilters do
  @moduledoc false

  def domain(%{meta: metadata} = event, {action, relation, wanted} = options) when is_list(wanted) do
    case :erlang.andalso(valid_action?(action),
           :lists.member(relation, [:sub, :super, :equal, :not_equal, :undefined])) do
      true -> outcome(domain_matches?(metadata, relation, wanted), action, event)
      false -> invalid(event, options)
    end
  end

  def domain(event, options), do: invalid(event, options)

  def level(%{level: level} = event, {action, operator, threshold} = options) do
    case :erlang.andalso(valid_action?(action), :erlang.andalso(level?(threshold), level_operator?(operator))) do
      true ->
        comparison = :logger.compare_levels(level, threshold)
        outcome(level_matches?(comparison, operator), action, event)

      false ->
        invalid(event, options)
    end
  end

  def level(event, options), do: invalid(event, options)

  def progress(event, action) do
    case valid_action?(action) do
      true -> outcome(progress?(event), action, event)
      false -> invalid(event, action)
    end
  end

  def remote_gl(event, action) do
    case valid_action?(action) do
      true -> outcome(remote_group?(event), action, event)
      false -> invalid(event, action)
    end
  end

  defp valid_action?(:log), do: true
  defp valid_action?(:stop), do: true
  defp valid_action?(_), do: false

  defp outcome(false, _, _), do: :ignore
  defp outcome(true, :log, event), do: event
  defp outcome(true, :stop, _), do: :stop

  defp invalid(event, options), do: :erlang.error(:badarg, [event, options])

  defp domain_matches?(%{domain: actual}, relation, wanted), do: compare_domain(relation, actual, wanted)
  defp domain_matches?(%{}, relation, _), do: :lists.member(relation, [:undefined, :not_equal])
  defp domain_matches?(metadata, _, _), do: :erlang.error({:badmap, metadata})

  defp compare_domain(:sub, actual, wanted), do: prefix?(wanted, actual)
  defp compare_domain(:super, actual, wanted), do: prefix?(actual, wanted)
  defp compare_domain(:equal, actual, wanted), do: actual === wanted
  defp compare_domain(:not_equal, actual, wanted), do: actual != wanted
  defp compare_domain(:undefined, _, _), do: false

  defp prefix?(prefix, values) when :erlang.andalso(is_list(prefix), is_list(values)),
    do: :lists.prefix(prefix, values)

  defp prefix?(_, _), do: false

  defp level?(level),
    do: :lists.member(level, [:emergency, :alert, :critical, :error, :warning, :notice, :info, :debug])

  defp level_operator?(operator), do: :lists.member(operator, [:eq, :neq, :lt, :lteq, :gt, :gteq])

  defp level_matches?(:eq, operator), do: :lists.member(operator, [:eq, :lteq, :gteq])
  defp level_matches?(:lt, operator), do: :lists.member(operator, [:lt, :lteq, :neq])
  defp level_matches?(:gt, operator), do: :lists.member(operator, [:gt, :gteq, :neq])

  defp progress?(%{msg: {:report, %{label: {_, :progress}}}}), do: true
  defp progress?(_), do: false

  defp remote_group?(%{meta: %{gl: leader}}) when is_pid(leader),
    do: :erlang.node(leader) !== :erlang.node()

  defp remote_group?(_), do: false
end
