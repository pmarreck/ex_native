# Rejected: bytes that end the atom after a lead byte that no valid
# character starts with are incomplete, as Erlang's unicode module judges.
:"\xF5\x80\x80"
