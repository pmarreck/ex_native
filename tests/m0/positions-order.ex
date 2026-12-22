defmodule MyApp.Order do
  defp get, do: Application.fetch_env!(:my_app, :late)
  defp dispatch(m), do: IO.puts(apply(m, :run, []))
  defp field, do: String.to_atom(System.get_env("KEY", "label"))
  defp first(xs), do: hd(Enum.uniq(xs))
  defp sorted(xs), do: Enum.sort(xs)
  def unique, do: dispatch(first(get()))
  def second, do: dispatch(hd(tl(Enum.uniq(get()))))
  def last_sorted, do: dispatch(List.last(sorted(get())))
  def first_sorted, do: dispatch(hd(sorted(get())))
  def combined, do: dispatch(List.last(Enum.uniq(sorted(get()))))
  def descending, do: dispatch(hd(Enum.uniq(Enum.reverse(sorted(get())))))
  def printed, do: IO.inspect(Enum.sort(Enum.uniq(get())))
  def uncertain do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(hd(sorted(get())))
  end
  def known do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(first(get()))
  end
  def replaced do
    Application.put_env(:my_app, :late, [Missing.Other, MyApp.Handler])
    dispatch(List.last(sorted(get())))
  end
  defp top(xs), do: Enum.max(xs)
  def highest, do: dispatch(top(get()))
  def last_equal, do: dispatch(top(Enum.reverse(get())))
  def smallest, do: dispatch(Enum.min(get()))
  def low, do: dispatch(Enum.min(Application.fetch_env!(:my_app, :bounds)))
  def high, do: dispatch(Enum.max(Application.fetch_env!(:my_app, :bounds)))
  def low_printed, do: IO.inspect(Enum.min(get()))
  def changing do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(Enum.max(get()))
  end
  defp alternate, do: Application.fetch_env!(:my_app, :alternate)
  defp position(xs, i), do: Enum.fetch!(xs, i)
  defp with_default(xs, i, default), do: Enum.at(xs, i, default)
  def indexed, do: dispatch(Enum.at(get(), 1))
  def indexed_bad, do: dispatch(Enum.at(get(), -1))
  def numbered, do: dispatch(position(get(), -2))
  def fetched_bad, do: dispatch(Enum.fetch!(get(), 2))
  def fetched_copy, do: dispatch(Enum.fetch!(Enum.reverse(get()), -1))
  def skipped, do: dispatch(with_default(get(), 0, alternate()))
  def used, do: dispatch(with_default(get(), 3, alternate()))
  def dynamic, do: dispatch(position(get(), String.to_integer(System.get_env("I", "0"))))
  def fetched_data, do: IO.inspect(Enum.fetch!(get(), -1))
  def eager do
    dispatch(Enum.at(get(), -3, announce()))
  end
  defp announce do
    IO.puts("evaluated")
    alternate()
  end
  defp wrap, do: get()
  defp wrap2, do: wrap()
  def early, do: dispatch(Enum.at(wrap(), 0, announce()))
  def direct, do: dispatch(Enum.at(wrap2(), -2, announce()))
  def tail_default, do: dispatch(Enum.at(tl(get()), 0, alternate()))
  def reverse_default, do: dispatch(Enum.at(Enum.reverse(get()), -1, alternate()))
  def dropped_default, do: dispatch(Enum.at(Enum.drop(get(), -1), -2, alternate()))
  def taken_default, do: dispatch(Enum.at(Enum.take(get(), 2), -1, alternate()))
  def tail_outside, do: dispatch(Enum.at(tl(get()), 2, alternate()))
  def reverse_outside, do: dispatch(Enum.at(Enum.reverse(get()), -4, alternate()))
  def taken_outside, do: dispatch(Enum.at(Enum.take(get(), 2), 2, alternate()))
  def shortened do
    Application.put_env(:my_app, :late, [MyApp.Handler])
    dispatch(Enum.at(wrap(), -2, announce()))
  end
  def known_unique, do: dispatch(Enum.at(Enum.uniq(get()), 0, announce()))
  def unique_reverse, do: dispatch(Enum.at(Enum.uniq(Enum.reverse(get())), -1, announce()))
  def unique_out, do: dispatch(Enum.at(Enum.uniq(get()), 2, announce()))
  def either, do: dispatch(Enum.at(if(field() == :label, do: get(), else: []), 0, alternate()))
  def either_bound do
    choices = if field() == :label, do: get(), else: []
    dispatch(Enum.at(choices, 0, alternate()))
  end
  defp choose, do: if(field() == :label, do: get(), else: [])
  def either_called, do: dispatch(Enum.at(choose(), 0, alternate()))
  def either_longer, do: dispatch(Enum.at(if(field() == :label, do: get(), else: [MyApp.Handler]), -2, alternate()))
  def both_ok, do: dispatch(Enum.at(if(field() == :label, do: get(), else: [MyApp.Handler]), 0, alternate()))
  def either_reversed, do: dispatch(Enum.at(Enum.reverse(choose()), -1, alternate()))
  def either_valid do
    fallback = Application.fetch_env!(:my_app, :handler)
    dispatch(Enum.at(choose(), 0, fallback))
  end
  def unique_cut, do: dispatch(Enum.at(Enum.uniq(Enum.take(get(), 2)), -1, announce()))
  def unique_dropped, do: dispatch(Enum.at(Enum.drop(Enum.uniq(get()), 1), 1, announce()))
  def unique_written do
    Application.put_env(:my_app, :late, [MyApp.Handler, MyApp.Handler])
    dispatch(Enum.at(Enum.uniq(get()), 1, alternate()))
  end
  defp end_default, do: Application.fetch_env!(:my_app, :alternate)
  def first_default, do: dispatch(List.first(get(), end_default()))
  def reversed_last, do: dispatch(List.last(Enum.reverse(get()), end_default()))
  def maybe_empty, do: dispatch(List.first(choose(), end_default()))
  def last_distinct, do: dispatch(List.last(Enum.uniq(Enum.reverse(get())), announce()))
  def take_none, do: dispatch(List.first(Enum.take(get(), 0), end_default()))
  def first_slice, do: dispatch(List.first(Enum.take(get(), 2), end_default()))
  def first_distinct, do: dispatch(List.first(Enum.uniq(get()), announce()))
  def changed_endpoint do
    Application.put_env(:my_app, :late, [])
    dispatch(List.first(get(), end_default()))
  end
  def empty_endpoint, do: dispatch(List.last(Enum.drop(get(), 3), end_default()))
  def short_endpoint, do: dispatch(List.last(Enum.take(get(), 2), announce()))
  def switched_endpoint do
    fallback = Application.fetch_env!(:my_app, :handler)
    dispatch(List.first(choose(), fallback))
  end
  def either_ints, do: dispatch(Enum.at(if(field() == :label, do: get(), else: [1]), 1, alternate()))
  def either_text, do: dispatch(Enum.at(if(field() == :label, do: get(), else: ["x"]), -2, alternate()))
  def short_choice, do: dispatch(Enum.at(if(field() == :label, do: get(), else: [1]), 0, alternate()))
  def many_drops do
    xs = [MyApp.Handler, MyApp.Handler, MyApp.Handler, MyApp.Handler, MyApp.Handler, MyApp.Handler, MyApp.Handler, MyApp.Handler]
    other = Enum.drop(Enum.drop(xs, 1), 6)
    opts = if field() == :label, do: get(), else: other
    dispatch(Enum.at(opts, 1, alternate()))
  end
  defp from_right, do: Application.fetch_env!(:my_app, :reverse)
  defp twice, do: Enum.concat(get(), get())
  def right_good, do: dispatch(Enum.at(Enum.concat(get(), from_right()), 4))
  def right_bad, do: dispatch(Enum.at(Enum.concat(get(), from_right()), 3))
  def right_bad_neg, do: dispatch(Enum.at(Enum.concat(get(), from_right()), -2))
  def left_good, do: dispatch(Enum.at(Enum.concat(get(), from_right()), 0))
  def left_bad, do: dispatch(Enum.at(Enum.concat(get(), from_right()), -3))
  def list_first, do: dispatch(List.first(Enum.concat(get(), from_right())))
  def list_last, do: dispatch(List.last(Enum.concat(get(), from_right())))
  def join_good, do: dispatch(Enum.at(twice(), 3, announce()))
  def join_bad, do: dispatch(Enum.at(twice(), 5))
  def join_empty, do: dispatch(Enum.at(Enum.concat([], get()), 0, announce()))
  def join_empty_right, do: dispatch(Enum.at(Enum.concat(get(), []), -2, announce()))
  def append_good, do: dispatch(Enum.at(get() ++ from_right(), 0))
  def append_bad, do: dispatch(Enum.at(get() ++ from_right(), 3))
  def append_last, do: dispatch(List.last(get() ++ from_right()))
  def second_list_last, do: dispatch(Enum.at(get() ++ from_right(), -1, announce()))
  def second_list_first, do: dispatch(Enum.fetch!(get() ++ from_right(), -2))
  def concat_eager, do: dispatch(Enum.at(Enum.concat(get(), from_right()), 4, announce()))
  def result_outside, do: dispatch(Enum.at(Enum.concat(get(), from_right()), 5, announce()))
  def literal_before, do: dispatch(Enum.at([MyApp.Handler] ++ from_right(), 1))
  def written_right do
    Application.put_env(:my_app, :reverse, [MyApp.Handler, Missing.Other])
    dispatch(List.last(get() ++ from_right()))
  end
  def slice_good, do: dispatch(List.first(Enum.drop(Enum.drop(get() ++ from_right(), 2), 2)))
  def slice_bad, do: dispatch(List.first(Enum.drop(Enum.drop(get() ++ from_right(), 2), 1)))
  def folded_bad, do: dispatch(List.last(Enum.take(Enum.reverse(get() ++ from_right()), 3)))
  defp joined(a, b), do: a ++ b
  defp nested(a, b), do: Enum.concat(b, a)
  def forwarded_first, do: dispatch(List.first(joined(get(), from_right())))
  def forwarded_last, do: dispatch(List.last(nested(from_right(), get())))
  def forwarded_bad, do: dispatch(Enum.at(joined(get(), from_right()), 3))
  def forwarded_bad_enum, do: dispatch(Enum.at(nested(from_right(), get()), 3))
  def variable_left do
    xs = if field() == :label, do: get(), else: []
    dispatch(Enum.at(xs ++ from_right(), 0))
  end
  def variable_right do
    xs = if field() == :label, do: get(), else: []
    dispatch(List.last(from_right() ++ xs))
  end
  def shifted_good, do: dispatch(List.first(Enum.take(get(), 2) ++ from_right()))
  def shifted_bad, do: dispatch(Enum.at(Enum.take(get(), 2) ++ from_right(), 2))
  def unknown_right do
    Application.put_env(:my_app, :reverse, [MyApp.Handler, field()])
    dispatch(List.last(get() ++ from_right()))
  end
  def safe_written do
    Application.put_env(:my_app, :reverse, [Missing.Other, MyApp.Handler])
    dispatch(List.last(get() ++ from_right()))
  end
  def literal_head, do: dispatch(Enum.at([Missing.Lit] ++ get(), 0))
  def literal_direct, do: dispatch(Enum.at([Missing.Lit], 0))
  defp put_then_get do
    Application.put_env(:my_app, :reverse, [MyApp.Handler, Missing.Other])
    get()
  end
  def written_in_left, do: dispatch(List.last(put_then_get() ++ from_right()))
  def chain_overflow, do: dispatch(Enum.at(get() ++ (get() ++ get()), 8, announce()))
  def alias_first, do: dispatch(Enum.at([alternate()] ++ get(), 0))
  def alt_literal, do: dispatch(Enum.at([1] ++ get(), 3))
  def appended_data, do: IO.inspect(Enum.at(get() ++ from_right(), 3))
  def raised do
    try do
      literal_head()
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
  end
  def selected_write do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(Enum.fetch!(get(), -1))
  end
  defp wrapping(a, b), do: joined(a, b)
  defp flipping(a, b), do: wrapping(b, a)
  defp translated(a, b) do
    left = a
    joined(left, b)
  end
  defp decorated(a), do: a ++ from_right()
  defp tagged(a), do: [MyApp.Handler] ++ a
  def wrap_first, do: dispatch(List.first(wrapping(get(), from_right())))
  def flip_missing, do: dispatch(List.first(flipping(get(), from_right())))
  def flip_good, do: dispatch(Enum.at(flipping(get(), from_right()), 2))
  def let_first, do: dispatch(List.first(translated(get(), from_right())))
  def suffix_last, do: dispatch(List.last(decorated(get())))
  def tag_good, do: dispatch(Enum.at(tagged(from_right()), 2))
  def tag_missing, do: dispatch(Enum.at(tagged(from_right()), 1))
  def wrap_write do
    Application.put_env(:my_app, :reverse, [MyApp.Handler, field()])
    dispatch(List.last(wrapping(get(), from_right())))
  end
  defp write_suffix do
    Application.put_env(:my_app, :reverse, [MyApp.Handler, Missing.Written])
    get()
  end
  defp redirected(a) do
    left = a
    right = from_right()
    wrapping(left, right)
  end
  def indirect_bad, do: dispatch(List.last(decorated(write_suffix())))
  def redirected_bad, do: dispatch(List.last(redirected(write_suffix())))
  def tagged_missing, do: dispatch(List.last(tagged(get())))
  def literal_data, do: IO.inspect(List.last(wrapping(from_right(), get())))
  def wrapped_ordinary, do: dispatch(List.first(wrapping([Missing.Lit], get())))
  defp skip(a, _b), do: wrapping(a, a)
  def skip_inactive, do: dispatch(List.first(skip(get(), from_right())))
  def skip_active, do: dispatch(List.last(skip(get(), from_right())))
  defp indirect_duplicate(a, b), do: flipping(b, a)
  def duplicate_bad, do: dispatch(Enum.at(indirect_duplicate(get(), from_right()), 3))
  def duplicate_ok, do: dispatch(Enum.at(indirect_duplicate(get(), from_right()), 4))
  def saved_before_write do
    saved = from_right()
    left = write_suffix()
    dispatch(List.last(wrapping(left, saved)))
  end
  defp replace_suffix do
    Application.put_env(:my_app, :reverse, [Missing.Other, MyApp.Handler])
    get()
  end
  def valid_after_write, do: dispatch(List.last(decorated(replace_suffix())))
  def direct_bad, do: dispatch(List.last(wrapping(write_suffix(), from_right())))
  def direct_saved do
    saved = from_right()
    dispatch(List.last(wrapping(write_suffix(), saved)))
  end
  defp prepend(a, list), do: [a | list]
  defp prefix(a, list), do: [a] ++ list
  defp paired(a, b, list), do: [a, b | list]
  defp success, do: Application.fetch_env!(:my_app, :handler)
  def cons_bad, do: dispatch(List.last([MyApp.Handler | get()]))
  def cons_first, do: dispatch(List.first([success() | get()]))
  def cons_second, do: dispatch(Enum.at([alternate() | get()], 1))
  def cons_head, do: dispatch(hd([alternate() | get()]))
  def cons_tail, do: dispatch(hd(tl([alternate() | get()])))
  def cons_nested, do: dispatch(Enum.at([success(), alternate() | get()], 1))
  def via_bad, do: dispatch(List.last(prepend(success(), get())))
  def via_first, do: dispatch(List.first(prepend(success(), get())))
  def via_second, do: dispatch(Enum.at(prepend(alternate(), get()), 1))
  def via_head, do: dispatch(hd(prepend(alternate(), get())))
  def via_nested, do: dispatch(Enum.at(paired(success(), alternate(), get()), 1))
  def prefix_bad, do: dispatch(List.last(prefix(success(), get())))
  def prefix_good, do: dispatch(Enum.at(prefix(alternate(), get()), 2))
  def prefix_head, do: dispatch(hd(prefix(alternate(), get())))
  def via_write do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(List.last(prepend(success(), get())))
  end
  def via_data, do: IO.inspect(List.last(prepend(success(), get())))
  defp suffix(list, a), do: list ++ [a]
  defp joined_cons(head, list, right), do: [head | list] ++ right
  defp wrap_prepend(list, head), do: prepend(head, list)
  defp set_late do
    Application.put_env(:my_app, :late, [MyApp.Handler, Missing.Later])
    success()
  end
  defp reset_late do
    Application.put_env(:my_app, :late, [Missing.Previous, MyApp.Handler])
    get()
  end
  def suffix_missing, do: dispatch(List.last(suffix(get(), alternate())))
  def suffix_selected, do: dispatch(List.last(suffix(get(), success())))
  def joined_cons_missing, do: dispatch(Enum.at(joined_cons(success(), get(), from_right()), 3))
  def joined_cons_ok, do: dispatch(Enum.at(joined_cons(success(), get(), from_right()), 2))
  def wrap_prepend_bad, do: dispatch(List.first(wrap_prepend(get(), alternate())))
  def prepended_saved do
    saved = get()
    dispatch(List.last([set_late() | saved]))
  end
  def prepended_changed, do: dispatch(List.last([set_late() | get()]))
  def prepended_reset, do: dispatch(List.last([set_late() | reset_late()]))
  def written_head do
    Application.put_env(:my_app, :handler, field())
    dispatch(List.first([success() | get()]))
  end
  defp flag(l), do: [:inet6 | l]
  def flag_pairs, do: dispatch(Keyword.get([:inet6 | Application.fetch_env!(:my_app, :pairs)], :handler))
  def flag_wrapped, do: dispatch(Keyword.get(flag(Application.fetch_env!(:my_app, :pairs)), :handler))
  defp mark(a), do: [a | get()]
  def mark_changed, do: dispatch(List.last(mark(set_late())))
  defp lead(l), do: prepend(MyApp.Handler, l)
  def lead_bad, do: dispatch(List.last(lead(get())))
  def chain_ok, do: dispatch(List.first(prepend(success(), prepend(success(), prepend(success(), prepend(success(), get()))))))
  def improper_ok, do: dispatch(hd([MyApp.Handler | alternate()]))
  def chain_long, do: dispatch(List.first(prepend(success(), prepend(success(), prepend(success(), prepend(success(), prepend(success(), prepend(success(), get()))))))))
  defp pairs, do: Application.fetch_env!(:my_app, :pairs)
  def mixed_good, do: dispatch(Keyword.get([alternate() | Application.fetch_env!(:my_app, :both)], :handler))
  def mixed_bad, do: dispatch(Keyword.get([alternate() | pairs()], :handler))
  def mixed_head, do: dispatch(hd([alternate() | pairs()]))
  def mixed_wrapped, do: dispatch(Keyword.get(prepend(alternate(), pairs()), :handler))
  def mixed_improper, do: dispatch(hd([alternate() | success()]))
  defp pass(a, b), do: prepend(a, b)
  def indirect_chain, do: dispatch(List.first(pass(success(), pass(success(), pass(success(), pass(success(), get()))))))
  def chain_endpoint, do: dispatch(List.last(prepend(success(), prepend(success(), prepend(success(), prepend(success(), get()))))))
  def chain_inside, do: dispatch(Enum.at(prepend(success(), prepend(success(), prepend(success(), prepend(success(), get())))), 4))
  def atom_simple, do: dispatch(alternate())
  def atom_only, do: dispatch(hd([alternate()]))
  def atom_pair, do: dispatch(hd([alternate(), success()]))
  def atom_data, do: dispatch(hd([success() | alternate()]))
  def atom_end, do: dispatch(tl([success() | alternate()]))
  def atom_head, do: dispatch(hd([alternate() | :ok]))
  def atom_extra do
    IO.inspect(get())
    dispatch(hd([alternate() | success()]))
  end
  def atom_adjust, do: dispatch(hd([success(), alternate() | :ok]))
  def atom_after, do: dispatch(hd(tl([success(), alternate() | :ok])))
  def terminal_pattern do
    [_ | last] = [success() | alternate()]
    dispatch(last)
  end
  def terminal_twice, do: dispatch(tl(tl([success(), success() | alternate()])))
  def terminal_kept, do: dispatch(tl([alternate() | success()]))
  def save_cons_head do
    Application.put_env(:my_app, :late, [alternate() | get()])
    dispatch(hd(get()))
  end
  def save_cons_second do
    Application.put_env(:my_app, :late, [alternate() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def save_cons_last do
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(List.last(get()))
  end
  def save_literal_tail do
    Application.put_env(:my_app, :late, [MyApp.Handler | [Missing.Written]])
    dispatch(List.last(get()))
  end
  def save_unknown_tail do
    Application.put_env(:my_app, :late, [MyApp.Handler | [field()]])
    dispatch(List.last(get()))
  end
  def ignore_unknown_tail do
    Application.put_env(:my_app, :late, [MyApp.Handler | [field()]])
    dispatch(hd(get()))
  end
  def ignore_unknown_head do
    Application.put_env(:my_app, :late, [field() | [MyApp.Handler]])
    dispatch(List.last(get()))
  end
  def save_helper_head do
    Application.put_env(:my_app, :late, prepend(alternate(), get()))
    dispatch(hd(get()))
  end
  def save_helper_last do
    Application.put_env(:my_app, :late, prepend(success(), get()))
    dispatch(List.last(get()))
  end
  def cross_save_second do
    Application.put_env(:my_app, :mods, [alternate() | get()])
    dispatch(Enum.at(Application.fetch_env!(:my_app, :mods), 1))
  end
  def cross_save_last do
    Application.put_env(:my_app, :mods, [success() | get()])
    dispatch(List.last(Application.fetch_env!(:my_app, :mods)))
  end
  def save_replace do
    Application.put_env(:my_app, :late, [Missing.Written, MyApp.Handler])
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def save_conditional do
    if System.get_env("REPLACE", "yes") == "yes" do
      Application.put_env(:my_app, :late, [Missing.Optional])
    else
      :ok
    end
    Application.put_env(:my_app, :late, [success() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def save_earlier do
    captured = get()
    Application.put_env(:my_app, :late, [Missing.Written])
    Application.put_env(:my_app, :late, [success() | captured])
    dispatch(Enum.at(get(), 1))
  end
  def save_unknown_prefix do
    Application.put_env(:my_app, :late, [field() | get()])
    dispatch(hd(get()))
  end
  def save_skip_unknown do
    Application.put_env(:my_app, :late, [field() | get()])
    dispatch(Enum.at(get(), 1))
  end
  def save_tail_data do
    Application.put_env(:my_app, :late, [alternate() | get()])
    IO.inspect(Enum.at(get(), 1))
  end
  def explicit_first do
    Application.put_env(:my_app, :late, [MyApp.Handler, field()])
    dispatch(hd(get()))
  end
  def explicit_last do
    Application.put_env(:my_app, :late, [field(), MyApp.Handler])
    dispatch(List.last(get()))
  end
  def literal_first do
    Application.put_env(:my_app, :late, [MyApp.Handler | [Missing.Written]])
    dispatch(hd(get()))
  end
  def literal_last do
    Application.put_env(:my_app, :late, [Missing.Written | [MyApp.Handler]])
    dispatch(List.last(get()))
  end
  def identical_head do
    Application.put_env(:my_app, :late, [MyApp.Handler | [MyApp.Handler]])
    dispatch(hd(get()))
  end
  def identical_tail do
    Application.put_env(:my_app, :late, [MyApp.Handler | [MyApp.Handler]])
    dispatch(List.last(get()))
  end
  def bare_head do
    Application.put_env(:my_app, :late, [:"Elixir.MyApp.Handler" | [MyApp.Handler]])
    dispatch(hd(get()))
  end
  def bare_tail do
    Application.put_env(:my_app, :late, [MyApp.Handler | [:"Elixir.MyApp.Handler"]])
    dispatch(List.last(get()))
  end
  def deep_tail do
    Application.put_env(:my_app, :late, [Missing.Written | [Missing.Other | [MyApp.Handler]]])
    dispatch(List.last(get()))
  end
end
