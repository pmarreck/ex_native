# A prefix before an expression holding a `do` block takes every operator
# after it, `when` with keyword pairs too.
... f do end ** g when k: 1
- f do end ** g + 1
!
~~~ ...f do end + ... when k: 2
