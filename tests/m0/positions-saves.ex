defmodule MyApp.Saves do
  defp get, do: Application.fetch_env!(:my_app, :late)
  defp dispatch(m), do: IO.puts(apply(m, :run, []))
  defp computed do
    Enum.map(String.split(System.get_env("MODS", "Elixir.Missing.Opaque"), ","), &String.to_atom/1)
  end
  defp put_late(xs), do: Application.put_env(:my_app, :late, xs)
  defp pass_list(xs), do: put_late(xs)
  defp reversed, do: Application.fetch_env!(:my_app, :reverse)
  defp first_dispatch do
    put_late([MyApp.Handler | computed()])
    dispatch(hd(get()))
  end
  defp build(m) do
    xs = [m]
    pass_list(xs)
  end
  defp mods, do: Application.fetch_env!(:my_app, :mods)
  defp swap(xs), do: Application.put_env(:my_app, :mods, xs)
  def saved_source do
    first_dispatch()
    m = hd(mods())
    swap([Missing.Bad])
    build(m)
    dispatch(hd(get()))
  end
  def saved_bad do
    first_dispatch()
    m = hd(reversed())
    Application.put_env(:my_app, :reverse, [MyApp.Handler])
    build(m)
    dispatch(hd(get()))
  end
  def through_list do
    first_dispatch()
    m = hd(mods())
    swap([Missing.Bad])
    pass_list([m])
    dispatch(hd(get()))
  end
  def through_nested do
    first_dispatch()
    m = hd(mods())
    n = m
    swap([Missing.Bad])
    build(n)
    dispatch(hd(get()))
  end
  def across_drop do
    first_dispatch()
    m = hd(mods())
    Application.delete_env(:my_app, :mods)
    build(m)
    dispatch(hd(get()))
  end
  def saved_then_live do
    first_dispatch()
    m = hd(mods())
    swap([Missing.Bad])
    build(m)
    dispatch(hd(get()))
    dispatch(hd(mods()))
  end
  def live_then_saved do
    first_dispatch()
    m = hd(mods())
    swap([MyApp.Handler])
    dispatch(hd(mods()))
    build(m)
    dispatch(hd(get()))
  end
  def overwritten_first do
    first_dispatch()
    swap([Missing.Bad])
    m = hd(mods())
    swap([MyApp.Handler])
    build(m)
    dispatch(hd(get()))
  end
  def maybe_before do
    first_dispatch()
    if System.get_env("SECOND") == "1", do: swap([Missing.Bad]), else: :ok
    m = hd(mods())
    swap([MyApp.Handler])
    build(m)
    dispatch(hd(get()))
  end
  def maybe_after do
    first_dispatch()
    m = hd(mods())
    if System.get_env("SECOND") == "1", do: swap([Missing.Bad]), else: :ok
    build(m)
    dispatch(hd(get()))
  end
  defp step(0), do: :ok
  defp step(n) do
    m = hd(mods())
    swap([Missing.Bad])
    build(m)
    dispatch(hd(get()))
    step(n-1)
  end
  def repeated_read do
    first_dispatch()
    step(2)
  end
  def after_transform do
    first_dispatch()
    m = hd(Enum.reverse(mods()))
    swap([MyApp.Handler])
    build(m)
    dispatch(hd(get()))
  end
  def swapped_call do
    first_dispatch()
    m = hd(mods())
    swap([Missing.Bad])
    n = hd(mods())
    build(m)
    build(n)
    dispatch(hd(get()))
  end
  def saved_call do
    first_dispatch()
    m = hd(mods())
    swap([Missing.Bad])
    n = hd(mods())
    build(n)
    build(m)
    dispatch(hd(get()))
  end
  def delete_default do
    first_dispatch()
    Application.delete_env(:my_app, :mods)
    m = List.first(Application.get_env(:my_app, :mods, [Missing.Bad]))
    build(m)
    dispatch(hd(get()))
  end
  def optional_default do
    first_dispatch()
    if System.get_env("SECOND") == "1", do: Application.delete_env(:my_app, :mods), else: :ok
    build(hd(Application.get_env(:my_app, :mods, [Missing.Bad])))
    dispatch(hd(get()))
  end
  def missing_default do
    first_dispatch()
    Application.delete_env(:my_app, :mods)
    pass_list([List.first(Application.get_env(:my_app, :mods, []), Missing.Bad)])
    dispatch(hd(get()))
  end
  def default_side_effect do
    first_dispatch()
    m = List.first(mods(), swap([Missing.Bad]))
    build(m)
    dispatch(hd(get()))
    dispatch(hd(mods()))
  end
  def cell_choice do
    first_dispatch()
    l = if System.get_env("SECOND") == "1", do: reversed(), else: mods()
    m = hd(l)
    build(m)
    dispatch(hd(get()))
  end
  def pattern_arm do
    first_dispatch()
    m = case System.get_env("SECOND") do
      "1" -> hd(reversed())
      _ -> hd(mods())
    end
    build(m)
    dispatch(hd(get()))
  end
  def nested_alias do
    first_dispatch()
    old = hd(mods())
    swap([Missing.Bad])
    next = hd(mods())
    m = if System.get_env("SECOND") == "1", do: next, else: old
    build(m)
    dispatch(hd(get()))
  end
  defp copy_current do
    m = hd(mods())
    build(m)
  end
  def twice do
    first_dispatch()
    copy_current()
    swap([Missing.Bad])
    copy_current()
    dispatch(hd(get()))
  end
  defp save_head do
    m = hd(mods())
    build(m)
  end
  def shared do
    first_dispatch()
    save_head()
    swap([Missing.Bad])
    save_head()
    dispatch(hd(get()))
  end
  def boot_saved do
    first_dispatch()
    m = hd(mods())
    swap([MyApp.Handler])
    build(m)
    dispatch(hd(get()))
  end
  def closure_head do
    f = hd([fn -> MyApp.Handler end])
    dispatch(f.())
  end
  def first_empty do
    first_dispatch()
    xs = if System.get_env("SECOND") == "1", do: [], else: mods()
    build(List.first(Enum.drop(xs, 2), MyApp.Handler))
    dispatch(hd(get()))
  end
  def last_empty do
    first_dispatch()
    xs = if System.get_env("SECOND") == "1", do: mods(), else: []
    pass_list([List.last(Enum.drop(xs, -2), MyApp.Handler)])
    dispatch(hd(get()))
  end
  def first_missing do
    first_dispatch()
    build(List.first(Enum.drop(mods(), 2), Missing.Bad))
    dispatch(hd(get()))
  end
  def last_missing do
    first_dispatch()
    build(List.last(Enum.take(mods(), 0), Missing.Bad))
    dispatch(hd(get()))
  end
  def first_dynamic do
    first_dispatch()
    build(List.first(Enum.drop(mods(), 2), String.to_atom(System.get_env("KEY"))))
    dispatch(hd(get()))
  end
  def first_some do
    first_dispatch()
    xs = if System.get_env("SECOND") == "1", do: mods(), else: []
    build(List.first(Enum.drop(xs, 1), MyApp.Handler))
    dispatch(hd(get()))
  end
  def last_some do
    first_dispatch()
    xs = if System.get_env("SECOND") == "1", do: [], else: reversed()
    build(List.last(Enum.drop(xs, -1), MyApp.Handler))
    dispatch(hd(get()))
  end
  def overwrite_empty do
    first_dispatch()
    swap([MyApp.Handler, MyApp.Handler, Missing.Bad])
    build(List.first(Enum.drop(mods(), 2), MyApp.Handler))
    dispatch(hd(get()))
  end
  def empty_config do
    first_dispatch()
    build(List.first(Enum.drop(mods(), 2), Application.fetch_env!(:my_app, :alternate)))
    dispatch(hd(get()))
  end
  defp install do
    put_late([Missing.Bad])
    MyApp.Handler
  end
  def empty_effect do
    first_dispatch()
    m = List.first(Enum.take(mods(), 0), install())
    dispatch(hd(get()))
    build(m)
    dispatch(hd(get()))
  end

  defp join(right, left), do: left ++ right
  def joined_last do
    put_late(computed() ++ [Missing.Bad, MyApp.Handler])
    dispatch(List.last(get()))
  end
  def joined_reverse do
    put_late(Enum.concat(computed(), [MyApp.Handler, Missing.Bad]))
    dispatch(Enum.at(Enum.reverse(get()), 1))
  end
  def joined_one do
    put_late(join([MyApp.Handler, Missing.Bad], computed()))
    dispatch(Enum.at(get(), -2))
  end
  def joined_left do
    put_late([Missing.Bad, MyApp.Handler] ++ computed())
    dispatch(Enum.fetch!(get(), 1))
  end
  def joined_bad do
    put_late(computed() ++ [MyApp.Handler, Missing.Bad])
    dispatch(List.last(get()))
  end
  def joined_dynamic do
    put_late(computed() ++ [MyApp.Handler])
    dispatch(Enum.at(get(), -2))
  end
  def joined_middle do
    put_late(computed() ++ [MyApp.Handler])
    dispatch(hd(get()))
  end
  def joined_default do
    put_late(computed() ++ [MyApp.Handler])
    dispatch(Enum.at(get(), -1, Application.fetch_env!(:my_app, :alternate)))
  end
  def joined_saved do
    put_late(computed() ++ [MyApp.Handler])
    saved = get()
    put_late([Missing.Bad])
    dispatch(List.last(saved))
  end
  def joined_overwritten do
    put_late(computed() ++ [MyApp.Handler])
    put_late(computed())
    dispatch(List.last(get()))
  end
  def joined_reverse_cons do
    put_late([MyApp.Handler | computed()])
    dispatch(List.last(Enum.reverse(get())))
  end
  def joined_cut do
    put_late(computed() ++ [MyApp.Handler])
    dispatch(List.last(Enum.reverse(Enum.take(Enum.reverse(get()), -1000))))
  end
  def joined_kept do
    put_late(computed() ++ [MyApp.Handler])
    dispatch(List.last(Enum.reverse(Enum.take(Enum.reverse(get()), 1000))))
  end

  defp suffix(rows), do: rows ++ [MyApp.Handler]
  defp prepend(rows), do: [MyApp.Handler] ++ rows
  defp bound_suffix(rows) do
    extra = [Missing.Padding, MyApp.Handler]
    Enum.concat(rows, extra)
  end
  defp indirect(rows), do: join([MyApp.Handler], rows)
  defp relay(rows), do: indirect(rows)
  defp reordered(rows, tail) do
    ends = tail
    join(ends, rows)
  end
  defp prepend_via(rows, head), do: join(rows, head)
  defp missing_suffix(rows), do: rows ++ [Missing.Absent]

  def helper_last do
    put_late(suffix(computed()))
    dispatch(List.last(get()))
  end
  def helper_head do
    put_late(prepend(computed()))
    dispatch(hd(get()))
  end
  def helper_bound do
    put_late(bound_suffix(computed()))
    dispatch(List.last(get()))
  end
  def helper_call do
    put_late(indirect(computed()))
    dispatch(List.last(get()))
  end
  def helper_relay do
    put_late(relay(computed()))
    dispatch(List.last(get()))
  end
  def helper_alias do
    put_late(reordered(computed(), [MyApp.Handler]))
    dispatch(List.last(get()))
  end
  def helper_swap do
    put_late(prepend_via(computed(), [MyApp.Handler]))
    dispatch(hd(get()))
  end
  def helper_absent do
    put_late(missing_suffix(computed()))
    dispatch(List.last(get()))
  end
  def helper_unknown do
    put_late(prepend(computed()))
    dispatch(List.last(get()))
  end
  def helper_nested do
    put_late(computed() ++ [Missing.Padding] ++ [MyApp.Handler])
    dispatch(List.last(get()))
  end

  defp label_atom, do: String.to_atom(System.get_env("LABEL", "Elixir.Missing.Label"))
  defp pad_right(rows), do: (rows ++ [MyApp.Handler]) ++ [label_atom()]
  defp pad_left(rows), do: [label_atom(), MyApp.Handler] ++ rows

  def fragments_left do
    put_late([Missing.First] ++ [MyApp.Handler] ++ computed())
    dispatch(Enum.at(get(), 1))
  end
  def fragments_right do
    put_late((computed() ++ [MyApp.Handler]) ++ [Missing.Last])
    dispatch(Enum.at(get(), -2))
  end
  def fragments_concat do
    put_late(Enum.concat(Enum.concat(computed(), [MyApp.Handler]), [Missing.Last]))
    dispatch(Enum.at(get(), -2))
  end
  def fragments_empty do
    put_late((computed() ++ [MyApp.Handler]) ++ [])
    dispatch(List.last(get()))
  end
  def fragments_swapped do
    put_late(join([Missing.Last], computed() ++ [MyApp.Handler]))
    dispatch(Enum.at(Enum.reverse(get()), 1))
  end
  def fragments_after do
    put_late(pad_right(computed()))
    dispatch(Enum.at(get(), -2))
  end
  def fragments_before do
    put_late(pad_left(computed()))
    dispatch(Enum.at(get(), 1))
  end
  def fragments_many do
    put_late([Missing.A] ++ [Missing.B] ++ [Missing.C] ++ [Missing.D] ++
      [Missing.E] ++ [Missing.F] ++ [Missing.G] ++ [Missing.H] ++
      [Missing.I] ++ [Missing.J] ++ [Missing.K] ++ [Missing.L] ++
      [MyApp.Handler] ++ computed())
    dispatch(Enum.at(get(), 12))
  end
  def fragments_bad_head do
    put_late([MyApp.Handler] ++ [Missing.Bad] ++ computed())
    dispatch(Enum.at(get(), 1))
  end
  def fragments_bad_tail do
    put_late(computed() ++ [Missing.Bad] ++ [MyApp.Handler])
    dispatch(Enum.at(get(), -2))
  end
  def fragments_dynamic_head do
    put_late(pad_left(computed()))
    dispatch(hd(get()))
  end
  def fragments_dynamic_tail do
    put_late(pad_right(computed()))
    dispatch(List.last(get()))
  end
  def fragments_unbounded do
    put_late(computed() ++ [MyApp.Handler] ++ computed())
    dispatch(Enum.at(get(), -2))
  end
  def fragments_cut do
    put_late(pad_right(computed()))
    dispatch(Enum.at(Enum.take(get(), 1000), -2))
  end
end
