# Accepted: spaces may follow a struct's `%`, and an item followed by a
# newline before `}` is read as one item.
% Foo{}
x ::% __MODULE__{}
%Postgrex.Error{
  "channel binding is required"
}
