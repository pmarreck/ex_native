defmodule Record do
  defmacro is_record(data) do
    quote do
      :erlang.andalso(
        :erlang.is_tuple(unquote(data)),
        :erlang.andalso(
          :erlang.>(:erlang.tuple_size(unquote(data)), 0),
          :erlang.is_atom(:erlang.element(1, unquote(data)))
        )
      )
    end
  end

  defmacro is_record(data, kind) do
    quote do
      :erlang.andalso(
        :erlang.is_tuple(unquote(data)),
        :erlang.andalso(
          :erlang.>(:erlang.tuple_size(unquote(data)), 0),
          :erlang."=:="(:erlang.element(1, unquote(data)), unquote(kind))
        )
      )
    end
  end

  defmacro defrecord(name, kv) do
    define_record(:defmacro, name, name, kv)
  end

  defmacro defrecord(name, tag, kv) do
    define_record(:defmacro, name, tag, kv)
  end

  defmacro defrecordp(name, kv) do
    define_record(:defmacrop, name, name, kv)
  end

  defmacro defrecordp(name, tag, kv) do
    define_record(:defmacrop, name, tag, kv)
  end

  defp define_record(kind, name, tag, kv) do
    quote bind_quoted: [kind: kind, name: name, tag: tag, kv: kv] do
      fields = Record.__fields__(kv)

      case kind do
        :defmacro ->
          defmacro unquote(name)() do
            Record.__record__(:build, unquote(tag), unquote(Macro.escape(fields)), [], __CALLER__)
          end

          defmacro unquote(name)(args) do
            Record.__record__(:build, unquote(tag), unquote(Macro.escape(fields)), args, __CALLER__)
          end

          defmacro unquote(name)(record, args) do
            Record.__record__(
              :access,
              unquote(tag),
              unquote(Macro.escape(fields)),
              record,
              args,
              __CALLER__
            )
          end

        :defmacrop ->
          defmacrop unquote(name)() do
            Record.__record__(:build, unquote(tag), unquote(Macro.escape(fields)), [], __CALLER__)
          end

          defmacrop unquote(name)(args) do
            Record.__record__(:build, unquote(tag), unquote(Macro.escape(fields)), args, __CALLER__)
          end

          defmacrop unquote(name)(record, args) do
            Record.__record__(
              :access,
              unquote(tag),
              unquote(Macro.escape(fields)),
              record,
              args,
              __CALLER__
            )
          end
      end
    end
  end
end
