#!/usr/bin/env bash
# All names are local test identities. Never install a trust root.
set -euo pipefail
umask 077
for root in ca other oldca; do
  dates=(-days 2)
  if [[ $root == oldca ]]; then dates=(-not_before 20200101000000Z -not_after 20200102000000Z); fi
  openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -noenc -x509 -sha256 "${dates[@]}" \
    -subj "/CN=$root" -addext basicConstraints=critical,CA:TRUE \
    -addext keyUsage=critical,keyCertSign -keyout "$root.key" -out "$root.pem"
  openssl x509 -in "$root.pem" -outform DER -out "$root.der"
done

issue() {
  local name=$1 signer=$2 serial=$3 usage=$4
  shift 4
  local -a key=(-newkey ec -pkeyopt ec_paramgen_curve:P-256)
  local -a issuer=(-CA "$signer.pem" -CAkey "$signer.key")
  if [[ $name == rsa ]]; then key=(-newkey rsa:2048); fi
  if [[ $signer == self ]]; then issuer=(-signkey "$name.key"); fi
  openssl req "${key[@]}" -noenc -subj "/CN=${subject:-$name}" -keyout "$name.key" -out "$name.req" 2>"$name.log" || {
    cat "$name.log" >&2
    exit 1
  }
  printf '%s\n' "$usage" > "$name.ext"
  openssl x509 -req -in "$name.req" "${issuer[@]}" -set_serial "$serial" -sha256 \
    -extfile "$name.ext" -out "$name.pem" "$@"
  openssl x509 -in "$name.pem" -outform DER -out "$name.der"
}
leaf=$'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth'
local_leaf="$leaf"$'\nsubjectAltName=DNS:localhost'
issue server ca 1 "$local_leaf" -days 2
issue self self 2 "$local_leaf" -days 2
issue localhost ca 3 "$leaf" -days 2
issue rsa ca 4 "$local_leaf" -days 2
issue expired ca 5 "$local_leaf" -not_before 20200101000000Z -not_after 20200102000000Z
issue wildcard ca 6 "$leaf"$'\nsubjectAltName=DNS:*.example.test' -days 2
issue ip ca 7 "$leaf"$'\nsubjectAltName=IP:127.0.0.1' -days 2
issue issuer ca 8 $'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign' -days 2
issue chained issuer 9 "$local_leaf" -days 2
issue wrongip ca 10 "$leaf"$'\nsubjectAltName=IP:127.0.0.2' -days 2
cat chained.pem issuer.pem > full.pem
issue future ca 11 "$local_leaf" -not_before 20990101000000Z -not_after 20990102000000Z
issue underold oldca 12 "$local_leaf" -days 2
subject=CA issue same ca 13 "$local_leaf" -days 2
issue leafku ca 14 "${local_leaf/digitalSignature/cRLSign}" -days 2
issue badku ca 15 $'basicConstraints=critical,CA:TRUE\nkeyUsage=critical,digitalSignature' -days 2
issue underbad badku 16 "$local_leaf" -days 2
cat underbad.pem badku.pem > badchain.pem
issue extra issuer 17 $'basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign' -days 2
issue deep extra 18 "$local_leaf" -days 2
cat deep.pem extra.pem issuer.pem > longchain.pem
# Same name and key, different permitted uses. Only the second path works.
openssl x509 -req -in issuer.req -CA ca.pem -CAkey ca.key -set_serial 19 \
  -sha256 -extfile badku.ext -days 2 -out restricted.pem
cat chained.pem restricted.pem issuer.pem > alternate.pem
