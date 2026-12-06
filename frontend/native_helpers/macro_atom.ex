defmodule ExNative.Std.Macro do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def inspect_atom(:literal, atom) when is_atom(atom), do: :exnative_bif.atom_spelling(:literal, atom)
  def inspect_atom(:key, atom) when is_atom(atom), do: :exnative_bif.atom_spelling(:key, atom)
  def inspect_atom(:remote_call, atom) when is_atom(atom), do: :exnative_bif.atom_spelling(:remote_call, atom)
end
