defmodule MyApp.Writes do
  defp get, do: Application.fetch_env!(:my_app, :late)
  defp dispatch(m), do: IO.puts(apply(m, :run, []))
  defp field, do: String.to_atom(System.get_env("KEY", "label"))
  defp alternate, do: Application.fetch_env!(:my_app, :alternate)
  defp prepend(a, list), do: [a | list]
  defp success, do: Application.fetch_env!(:my_app, :handler)
  def prior_tail_good do
    Application.put_env(:my_app, :late, [Missing.Earlier, MyApp.Handler])
    Application.put_env(:my_app, :late, [alternate() | get()])
    dispatch(List.last(get()))
  end
  def prior_head_good do
    Application.put_env(:my_app, :late, [Missing.Earlier, MyApp.Handler])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(hd(get()))
  end
  def prior_tail_bad do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Earlier])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(List.last(get()))
  end
  def prior_unknown do
    Application.put_env(:my_app, :late, [field(), MyApp.Handler])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def prior_skip_unknown do
    Application.put_env(:my_app, :late, [field(), MyApp.Handler])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 2))
  end
  def prior_empty do
    Application.put_env(:my_app, :late, [])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(List.last(get()))
  end
  def prior_captured do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Earlier])
    captured = get()
    Application.put_env(:my_app, :late, [Missing.Intervening])
    Application.put_env(:my_app, :late, [success() | captured])
    dispatch(Enum.at(get(), 1))
  end
  def prior_helper do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Earlier])
    Application.put_env(:my_app, :late, prepend(alternate(), get()))
    dispatch(Enum.at(get(), 1))
  end
  def prior_double do
    Application.put_env(:my_app, :late, [success() | get()])
    Application.put_env(:my_app, :late, [alternate() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def prior_double_bad do
    Application.put_env(:my_app, :late, [alternate() | get()])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def optional_before do
    if System.get_env("REPLACE", "yes") == "yes" do
      Application.put_env(:my_app, :late, [Missing.Optional])
    else
      :ok
    end
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def both_branches do
    if System.get_env("REPLACE", "yes") == "yes" do
      Application.put_env(:my_app, :late, [Missing.Branch])
    else
      Application.put_env(:my_app, :late, [MyApp.Handler])
    end
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def fallback_across_empty do
    old = if System.get_env("REPLACE", "yes") == "yes", do: [], else: [MyApp.Handler]
    Application.put_env(:my_app, :late, old)
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1, alternate()))
  end
  def three_writes do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Earlier])
    Application.put_env(:my_app, :late, [alternate() | get()])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 2))
  end
  def three_bad do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Earlier])
    Application.put_env(:my_app, :late, [alternate() | get()])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def repeated_read do
    Application.put_env(:my_app, :late, [alternate() | get()])
    captured = get()
    Application.put_env(:my_app, :late, [success() | captured])
    dispatch(Enum.at(captured, 0))
  end
  defp put_late(xs), do: Application.put_env(:my_app, :late, xs)
  def shared_writer do
    put_late([Missing.First, MyApp.Handler])
    put_late([success() | get()])
    dispatch(List.last(get()))
  end
  def shared_missing do
    put_late([Missing.First, MyApp.Handler])
    put_late([success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def captured_writer do
    put_late([MyApp.Handler])
    Enum.each([[Missing.Closure]], &put_late/1)
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def opaque_branch do
    old =
      if System.get_env("REPLACE", "yes") == "yes",
        do: [MyApp.Handler],
        else: Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
    Application.put_env(:my_app, :late, old)
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(List.last(get()))
  end
  def startup_direct do
    dispatch(List.last([alternate() | get()]))
    Application.put_env(:my_app, :late, [success() | get()])
  end
  def deleted_between do
    Application.put_env(:my_app, :late, [MyApp.Handler])
    Application.delete_env(:my_app, :late)
    Application.put_env(:my_app, :late, [success() | Application.get_env(:my_app, :late, [Missing.Deleted])])
    dispatch(Enum.at(get(), 1))
  end
  def shared_chain do
    put_late([MyApp.Handler])
    put_late([alternate() | get()])
    put_late([success() | get()])
    dispatch(Enum.at(get(), 2))
  end
  def shared_chain_bad do
    put_late([Missing.Chain])
    put_late([alternate() | get()])
    put_late([success() | get()])
    dispatch(Enum.at(get(), 2))
  end
  def startup_ok do
    dispatch(Enum.at([alternate() | get()], 1))
    Application.put_env(:my_app, :late, [success() | get()])
  end
  def opaque_final do
    old = if System.get_env("REPLACE", "yes") == "yes", do: [MyApp.Handler], else: Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
    Application.put_env(:my_app, :late, old)
    dispatch(List.last(get()))
  end
  def opaque_shared do
    old = if System.get_env("REPLACE", "yes") == "yes", do: [MyApp.Handler], else: Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
    put_late(old)
    put_late([success() | get()])
    dispatch(List.last(get()))
  end
  def opaque_unconditional do
    old = Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
    Application.put_env(:my_app, :late, old)
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(List.last(get()))
  end
  def cross_setting do
    Application.put_env(:my_app, :same, [MyApp.Handler, Missing.Later])
    Application.put_env(:my_app, :late, [alternate() | Application.fetch_env!(:my_app, :same)])
    dispatch(Enum.at(get(), 1))
  end
  defp computed, do: Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
  defp uncertain, do: if(System.get_env("REPLACE", "no") == "yes", do: [MyApp.Handler], else: computed())
  def overwritten do
    Application.put_env(:my_app, :late, uncertain())
    Application.put_env(:my_app, :late, [MyApp.Handler])
    dispatch(List.last(get()))
  end
  def opaque_head do
    Application.put_env(:my_app, :late, uncertain())
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(hd(get()))
  end
  def missing_head do
    Application.put_env(:my_app, :late, uncertain())
    Application.put_env(:my_app, :late, [Missing.Head | get()])
    dispatch(hd(get()))
  end
  def unknown_tail do
    Application.put_env(:my_app, :late, uncertain())
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def overwritten_shared do
    put_late(uncertain())
    put_late([MyApp.Handler])
    dispatch(hd(get()))
  end
  def missing_shared do
    put_late([MyApp.Handler])
    put_late(uncertain())
    dispatch(hd(get()))
  end
  def unknown_direct do
    Application.put_env(:my_app, :late, [success() | computed()])
    dispatch(List.last(get()))
  end
  def known_direct do
    Application.put_env(:my_app, :late, [MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def sealed_head do
    put_late([MyApp.Handler | computed()])
    put_late([alternate() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def missing_nested do
    put_late([Missing.Head | computed()])
    put_late([success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def first_of_two do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Second | computed()])
    dispatch(hd(get()))
  end
  def second_of_two do
    Application.put_env(:my_app, :late, [Missing.First, MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 1))
  end
  def second_missing do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Second | computed()])
    dispatch(Enum.at(get(), 1))
  end
  def last_unknown do
    Application.put_env(:my_app, :late, [MyApp.Handler, MyApp.Handler | computed()])
    dispatch(Enum.at(get(), -1))
  end
  def take_unknown do
    Application.put_env(:my_app, :late, [MyApp.Handler, MyApp.Handler | computed()])
    dispatch(List.last(Enum.take(get(), 3)))
  end
  def alias_expression do
    xs = [MyApp.Handler | computed()]
    Application.put_env(:my_app, :late, xs)
    dispatch(hd(get()))
  end
  def branch_loses_prefix do
    xs = if System.get_env("REPLACE", "no") == "yes", do: [MyApp.Handler | computed()], else: computed()
    Application.put_env(:my_app, :late, xs)
    dispatch(hd(get()))
  end
  def moved_head do
    put_late([MyApp.Handler | computed()])
    captured = get()
    put_late([Missing.Intervening])
    put_late([alternate() | captured])
    dispatch(Enum.at(get(), 1))
  end
  def reverse_tail do
    put_late([MyApp.Handler | computed()])
    put_late([success() | Enum.reverse(get())])
    dispatch(Enum.at(get(), 1))
  end
  def drop_tail do
    put_late([MyApp.Handler | computed()])
    put_late([success() | Enum.drop(get(), 1)])
    dispatch(Enum.at(get(), 1))
  end
  def first_default do
    put_late([MyApp.Handler | computed()])
    dispatch(List.first(get(), alternate()))
  end
  def index_default do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 0, alternate()))
  end
  def missing_default do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 100, alternate()))
  end
  def switched_branch do
    if System.get_env("REPLACE", "no") == "yes" do
      put_late([MyApp.Handler | computed()])
    else
      put_late(computed())
    end
    dispatch(hd(get()))
  end
  def alternating_sites do
    put_late([MyApp.Handler | computed()])
    a = get()
    put_late([Missing.Late | computed()])
    dispatch(hd(a))
  end
  def transformed do
    put_late([MyApp.Handler | computed()])
    moved = Enum.drop(get(), String.to_integer(System.get_env("DROP", "1")))
    put_late([success() | moved])
    dispatch(Enum.at(get(), 1))
  end
  defp parameter_prefix(x), do: put_late([x | computed()])
  def passed_parameter do
    parameter_prefix(Missing.Through)
    dispatch(hd(get()))
  end
  defp fallback_effect do
    Application.put_env(:my_app, :late, [Missing.Evaluated])
    alternate()
  end
  def eager_effect do
    put_late([MyApp.Handler | computed()])
    dispatch(List.first(get(), fallback_effect()))
    dispatch(hd(get()))
  end
  def index_effect do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 0, fallback_effect()))
    dispatch(hd(get()))
  end
  def input_before_effect do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 0, fallback_effect()))
  end
  def second_default do
    put_late([Missing.First, MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 1, alternate()))
  end
  def zero_or_one do
    put_late([MyApp.Handler, MyApp.Handler | computed()])
    index = if System.get_env("SECOND", "1") == "1", do: 1, else: 0
    dispatch(Enum.at(get(), index, alternate()))
  end
  def deep_default do
    put_late([MyApp.Handler | computed()])
    put_late([alternate() | get()])
    put_late([alternate() | get()])
    dispatch(Enum.at(get(), 2, alternate()))
  end
  def last_default do
    put_late([MyApp.Handler | computed()])
    dispatch(List.last(get(), alternate()))
  end
  def negative_default do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), -1, alternate()))
  end
  defp put_cons(m), do: Application.put_env(:my_app, :late, [m | computed()])
  def param_head_a do
    put_cons(MyApp.Handler)
    put_cons(Missing.Param)
    dispatch(hd(get()))
  end
  def param_head_b do
    put_cons(Missing.Param)
    put_cons(MyApp.Handler)
    dispatch(hd(get()))
  end
  defp put_sorted(xs), do: Application.put_env(:my_app, :late, Enum.sort(xs))
  defp put_reversed(xs), do: Application.put_env(:my_app, :late, Enum.reverse(xs))
  defp put_rejected(xs), do: Application.put_env(:my_app, :late, Enum.reject(xs, &(&1 == MyApp.Handler)))
  def body_sorted do
    put_sorted([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def body_reverse do
    put_reversed([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def body_rejected do
    put_rejected([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  defp reset_list do
    Application.put_env(:my_app, :late, [MyApp.Handler])
    alternate()
  end
  def effect_replaces do
    put_late([MyApp.Handler | computed()])
    dispatch(Enum.at(get(), 0, reset_list()))
    dispatch(hd(get()))
  end
  def full_after_partial do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
    put_late([Missing.First, MyApp.Handler])
    dispatch(Enum.at(get(), 1))
  end
  def partial_after_full do
    put_late([Missing.First, MyApp.Handler])
    dispatch(Enum.at(get(), 1))
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def full_after_partial_bad do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
    put_late([Missing.First, MyApp.Handler])
    dispatch(hd(get()))
  end
  def full_after_partial_branch do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
    put_late(if System.get_env("SECOND", "1") == "1", do: [MyApp.Handler], else: computed())
    dispatch(hd(get()))
  end
  defp pass_list(xs), do: put_late(xs)
  defp pass_again(xs), do: pass_list(xs)
  defp pass_atom(m), do: put_cons(m)
  defp one(m), do: Application.put_env(:my_app, :late, [m])
  defp pair(m), do: Application.put_env(:my_app, :late, [Missing.Bad, m])
  defp two(a, b), do: Application.put_env(:my_app, :late, [a, b])
  defp pass_pair(a, b), do: two(a, b)
  defp swap(a, b), do: two(b, a)
  defp first_dispatch do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def forwarded_list do
    first_dispatch()
    pass_list([MyApp.Handler])
    dispatch(hd(get()))
  end
  def forwarded_tail do
    first_dispatch()
    pass_again([Missing.Bad])
    pass_again([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def forwarded_atom do
    first_dispatch()
    pass_atom(Missing.Bad)
    pass_atom(MyApp.Handler)
    dispatch(hd(get()))
  end
  def single_argument do
    first_dispatch()
    one(Missing.Bad)
    one(MyApp.Handler)
    dispatch(hd(get()))
  end
  def another_slot do
    first_dispatch()
    pair(Missing.Bad)
    pair(MyApp.Handler)
    dispatch(Enum.at(get(), 1))
  end
  def forwarded_pair do
    first_dispatch()
    pass_pair(Missing.Bad, MyApp.Handler)
    dispatch(Enum.at(get(), 1))
  end
  def swapped_arguments do
    first_dispatch()
    swap(MyApp.Handler, Missing.Bad)
    dispatch(hd(get()))
  end
  def mixed_missing do
    first_dispatch()
    pair(MyApp.Handler)
    dispatch(hd(get()))
  end
  def forwarded_opaque do
    first_dispatch()
    pass_again([MyApp.Handler])
    pass_again(computed())
    dispatch(hd(get()))
  end
  def forwarded_snapshot do
    first_dispatch()
    pass_again([Missing.Bad])
    saved = get()
    pass_again([MyApp.Handler])
    dispatch(hd(saved))
  end
end
