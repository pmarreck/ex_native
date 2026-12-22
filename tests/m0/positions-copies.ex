defmodule MyApp.Copies do
  defp get, do: Application.fetch_env!(:my_app, :late)
  defp dispatch(m), do: IO.puts(apply(m, :run, []))
  defp computed do
    Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
  end
  defp put_late(xs), do: Application.put_env(:my_app, :late, xs)
  defp pass_list(xs), do: put_late(xs)
  defp pass_again(xs), do: pass_list(xs)
  defp first_dispatch do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  def mixed_chain do
    first_dispatch()
    pass_list([MyApp.Handler])
    saved = get()
    pass_again([Missing.Bad])
    dispatch(hd(saved))
    dispatch(hd(get()))
  end
  def saved_chain do
    first_dispatch()
    pass_list([MyApp.Handler])
    saved = get()
    pass_again([Missing.Bad])
    dispatch(hd(saved))
  end
  def recursive_forward do
    first_dispatch()
    pass_again([Missing.Bad])
    spin(2)
  end
  defp spin(0), do: :ok
  defp spin(n) do
    dispatch(hd(get()))
    pass_again([MyApp.Handler])
    spin(n - 1)
  end
  defp build(m) do
    xs = [m]
    pass_list(xs)
  end
  def build_bad do
    first_dispatch()
    build(MyApp.Handler)
    build(Missing.Bad)
    dispatch(hd(get()))
  end
  def build_ok do
    first_dispatch()
    build(Missing.Bad)
    build(MyApp.Handler)
    dispatch(hd(get()))
  end
  def self_ref do
    first_dispatch()
    pass_list([hd(get())])
    pass_list([hd(get())])
    dispatch(hd(get()))
  end
  def self_bad do
    first_dispatch()
    pass_list([Missing.Bad])
    pass_list([hd(get())])
    dispatch(hd(get()))
  end
  defp revisit(0), do: dispatch(hd(get()))
  defp revisit(n) do
    pass_list([hd(get())])
    revisit(n-1)
  end
  def circular_copy do
    first_dispatch()
    pass_again([Missing.Bad])
    revisit(2)
  end
  def circular_good do
    first_dispatch()
    revisit(2)
  end
  defp fresh(m), do: pass_list([m])
  defp list_two(m), do: pass_list([Missing.Other, m])
  defp wrong(xs), do: put_late(Enum.reverse(xs))
  defp transformed_after_build(m) do
    xs = [m, Missing.Bad]
    wrong(xs)
  end
  def from_call do
    first_dispatch()
    fresh(Missing.Bad)
    fresh(MyApp.Handler)
    dispatch(hd(get()))
  end
  def from_call_bad do
    first_dispatch()
    fresh(MyApp.Handler)
    fresh(Missing.Bad)
    dispatch(hd(get()))
  end
  def argument_second do
    first_dispatch()
    list_two(Missing.Bad)
    list_two(MyApp.Handler)
    dispatch(Enum.at(get(),1))
  end
  def argument_first do
    first_dispatch()
    list_two(MyApp.Handler)
    dispatch(hd(get()))
  end
  def transformed_builder do
    first_dispatch()
    transformed_after_build(MyApp.Handler)
    dispatch(hd(get()))
  end
  def current_after_copy do
    first_dispatch()
    pass_list([hd(get())])
    pass_list([Missing.Bad])
    dispatch(hd(get()))
  end
  def old_after_copy do
    first_dispatch()
    pass_list([hd(get())])
    saved = get()
    pass_list([Missing.Bad])
    dispatch(hd(saved))
  end
  def absent_second do
    first_dispatch()
    pass_list([hd(get())])
    dispatch(Enum.at(get(),1,Missing.Bad))
  end
  def branch_head do
    first_dispatch()
    if System.get_env("SECOND","1") == "1" do
      pass_list([Missing.Bad])
    else
      pass_list([hd(get())])
    end
    pass_list([hd(get())])
    dispatch(hd(get()))
  end
  def recursive_unknown do
    first_dispatch()
    pass_list(computed())
    revisit(2)
  end
  defp change_loop(0), do: dispatch(hd(get()))
  defp change_loop(n) do
    if System.get_env("SECOND","1") == "1" do
      pass_list([Missing.Bad])
    else
      pass_list([hd(get())])
    end
    change_loop(n-1)
  end
  def recursive_change do
    first_dispatch()
    change_loop(2)
  end
  def copy_after_drop do
    first_dispatch()
    pass_list([MyApp.Handler, Missing.Bad | computed()])
    pass_list([hd(tl(get()))])
    dispatch(hd(get()))
  end
  def copy_after_reverse do
    first_dispatch()
    pass_list([MyApp.Handler, Missing.Bad])
    pass_list([hd(Enum.reverse(get()))])
    dispatch(hd(get()))
  end
  defp mk(c), do: if(c, do: [Missing.Bad], else: [hd(get())])
  def copy_branch_literal do
    first_dispatch()
    pass_list(mk(System.get_env("SECOND") == "1"))
    dispatch(hd(get()))
  end
  def copy_branch_local do
    first_dispatch()
    xs = mk(System.get_env("SECOND") == "1")
    pass_list(xs)
    dispatch(hd(get()))
  end
  defp outer(m), do: build(m)
  def outer_bad do
    first_dispatch()
    outer(MyApp.Handler)
    outer(Missing.Bad)
    dispatch(hd(get()))
  end
  def outer_ok do
    first_dispatch()
    outer(Missing.Bad)
    outer(MyApp.Handler)
    dispatch(hd(get()))
  end
  def build_copy_bad do
    first_dispatch()
    build(Missing.Bad)
    build(hd(get()))
    dispatch(hd(get()))
  end
  def build_copy_ok do
    first_dispatch()
    build(hd(get()))
    dispatch(hd(get()))
  end
  def last_after_copy do
    first_dispatch()
    pass_list([Missing.Bad, MyApp.Handler])
    pass_list([hd(get())])
    dispatch(Enum.at(get(), -1))
  end
  def last_list do
    first_dispatch()
    pass_list([Missing.Bad, MyApp.Handler])
    pass_list([hd(get())])
    dispatch(List.last(get()))
  end
  def last_match do
    first_dispatch()
    pass_list([Missing.Bad, MyApp.Handler])
    pass_list([hd(get())])
    [m | _] = get()
    dispatch(m)
  end
  defp mods, do: Application.fetch_env!(:my_app, :mods)
  defp swap(xs), do: Application.put_env(:my_app, :mods, xs)
  def other do
    first_dispatch()
    pass_list([hd(Application.fetch_env!(:my_app, :mods))])
    dispatch(hd(get()))
  end
  def other_bad do
    first_dispatch()
    pass_list([hd(Application.fetch_env!(:my_app, :reverse))])
    dispatch(hd(get()))
  end
  def other_get do
    first_dispatch()
    pass_list([hd(mods())])
    dispatch(hd(get()))
  end
  def other_argument do
    first_dispatch()
    build(hd(mods()))
    dispatch(hd(get()))
  end
  def other_argument_bad do
    first_dispatch()
    build(hd(Application.fetch_env!(:my_app, :reverse)))
    dispatch(hd(get()))
  end
  def other_changed do
    first_dispatch()
    swap([Missing.Bad])
    pass_list([hd(mods())])
    dispatch(hd(get()))
  end
  def other_mutable do
    first_dispatch()
    if System.get_env("SECOND") == "1" do
      swap([Missing.Bad])
    else
      :ok
    end
    pass_list([hd(mods())])
    dispatch(hd(get()))
  end
  def other_reverse do
    first_dispatch()
    pass_list([hd(Enum.reverse(mods()))])
    dispatch(hd(get()))
  end
  def other_second do
    first_dispatch()
    pass_list([hd(mods())])
    dispatch(Enum.at(get(), 1, Missing.Bad))
  end
  def other_then_bad do
    first_dispatch()
    pass_list([hd(mods())])
    pass_list([Missing.Bad])
    dispatch(hd(get()))
  end
  def other_saved do
    first_dispatch()
    pass_list([hd(mods())])
    saved = get()
    pass_list([Missing.Bad])
    dispatch(hd(saved))
  end
  def other_repeated do
    first_dispatch()
    pass_list([hd(mods())])
    revisit(2)
  end
  defp reversed, do: Application.fetch_env!(:my_app, :reverse)
  def bound_value do
    first_dispatch()
    m = hd(mods())
    build(m)
    dispatch(hd(get()))
  end
  def bound_bad do
    first_dispatch()
    m = hd(reversed())
    build(m)
    dispatch(hd(get()))
  end
  def first_item do
    first_dispatch()
    pass_list([List.first(mods())])
    dispatch(hd(get()))
  end
  def first_bad do
    first_dispatch()
    pass_list([List.first(reversed())])
    dispatch(hd(get()))
  end
  def match_item do
    first_dispatch()
    [m | _] = mods()
    pass_list([m])
    dispatch(hd(get()))
  end
  def match_bad do
    first_dispatch()
    [m | _] = reversed()
    pass_list([m])
    dispatch(hd(get()))
  end
  def second_match do
    first_dispatch()
    [_, m | _] = reversed()
    pass_list([m])
    dispatch(hd(get()))
  end
  def second_match_bad do
    first_dispatch()
    [_, m | _] = mods()
    pass_list([m])
    dispatch(hd(get()))
  end
  def last_item do
    first_dispatch()
    build(List.last(reversed()))
    dispatch(hd(get()))
  end
  def last_bad do
    first_dispatch()
    build(List.last(mods()))
    dispatch(hd(get()))
  end
  def fallback do
    first_dispatch()
    pass_list([List.first(mods(), Missing.Bad)])
    dispatch(hd(get()))
  end
  def out_of_range do
    first_dispatch()
    pass_list([Enum.at(mods(),2,Missing.Bad)])
    dispatch(hd(get()))
  end
  def branch_list do
    first_dispatch()
    l = if System.get_env("SECOND") == "1", do: [Missing.Bad], else: mods()
    pass_list([List.first(l)])
    dispatch(hd(get()))
  end
  def branch_head_value do
    first_dispatch()
    m = if System.get_env("SECOND") == "1", do: Missing.Bad, else: hd(mods())
    build(m)
    dispatch(hd(get()))
  end
  def mutable_first do
    first_dispatch()
    if System.get_env("SECOND") == "1" do
      swap([Missing.Bad])
    else
      :ok
    end
    pass_list([List.first(mods())])
    dispatch(hd(get()))
  end
  def copied_reverse do
    first_dispatch()
    m = hd(Enum.reverse(mods()))
    build(m)
    dispatch(hd(get()))
  end
  def runtime_choice do
    first_dispatch()
    m = if System.get_env("SECOND") == "1", do: String.to_atom(System.get_env("KEY","Elixir.Missing.Computed")), else: hd(mods())
    build(m)
    dispatch(hd(get()))
  end
end
