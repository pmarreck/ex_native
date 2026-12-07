# Accepted: a bitstring may close on the next line of a clause head.
case x do
  <<len::int32(), bin::binary-size(len)
>> -> bin
end
