defmodule ExNativeNifProbe do
  def load(path), do: :erlang.load_nif(String.to_charlist(path), 0)
  def increment(_value), do: :erlang.nif_error(:not_loaded)

  def main do
    [library] = System.argv()
    :ok = load(library)
    42 = increment(41)

    try do
      increment(:invalid)
      raise "NIF accepted an invalid term"
    rescue
      ArgumentError -> IO.puts("BEAM NIF terms and errors matched")
    end
  end
end
