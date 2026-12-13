# Directives: alias and require in a module body and in function bodies,
# their options, multi-aliases, an alias removed by its own name, and how
# far an alias reaches past each construct that holds it.
defmodule ExpanderDirectivesTarget.Inner do
  def value, do: :inner
end

defmodule ExpanderDirectivesTarget.Other do
  def value, do: :other
end

defmodule ExpanderDirectives do
  alias ExpanderDirectivesTarget.Inner
  alias ExpanderDirectivesTarget.Other, as: Renamed, warn: false
  require ExpanderDirectivesTarget.Inner, as: Required

  def body_aliases, do: {Inner.value(), Renamed.value(), Required.value()}

  def multi_alias do
    alias ExpanderDirectivesTarget.{Inner, Other}
    {Inner, Other}
  end

  def returns_the_module, do: alias(ExpanderDirectivesTarget.Inner, as: Local)

  def requires_in_a_function, do: require(ExpanderDirectivesTarget.Other)

  def not_reached_from_another_function, do: Other

  def redefined do
    alias ExpanderDirectivesTarget.Inner, as: Twice
    alias ExpanderDirectivesTarget.Other, as: Twice
    Twice
  end

  def removed_by_its_own_name do
    alias ExpanderDirectivesTarget.Other, as: Gone
    alias Elixir.Gone
    Gone
  end

  def after_a_block do
    (
      alias ExpanderDirectivesTarget.Other, as: InBlock
      :ok
    )

    InBlock
  end

  def in_call_arguments, do: {alias(ExpanderDirectivesTarget.Other, as: InArgs), InArgs}

  def after_case(x) do
    case x do
      _ -> alias ExpanderDirectivesTarget.Other, as: InCase
    end

    InCase
  end

  def in_a_case_head(x) do
    case (alias ExpanderDirectivesTarget.Other, as: InHead; x) do
      _ -> InHead
    end
  end

  def after_cond(x) do
    cond do
      x -> alias ExpanderDirectivesTarget.Other, as: InCond
      true -> :no
    end

    InCond
  end

  def after_fn do
    fn -> alias ExpanderDirectivesTarget.Other, as: InFn end
    InFn
  end

  def after_try do
    try do
      alias ExpanderDirectivesTarget.Other, as: InTry
    rescue
      _ -> :error
    end

    InTry
  end

  def after_receive do
    receive do
      _ -> alias ExpanderDirectivesTarget.Other, as: InReceive
    after
      0 -> :timeout
    end

    InReceive
  end

  def after_for(list) do
    for _ <- list, do: alias(ExpanderDirectivesTarget.Other, as: InFor)
    InFor
  end
end
