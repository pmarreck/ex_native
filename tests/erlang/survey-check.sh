#!/usr/bin/env bash
# Invoke Bash as the compiler so it runs the local script named "check".
set -euo pipefail
survey=$(realpath "$1")
mkdir -p controls/project/{lib,src,_build,oracle_ebin}
cd controls
touch project/mix.exs
cat >check <<'SH'
set -euo pipefail
[[ -d $1/src && -d $1/lib && -f $1/mix.exs && ! -e $1/_build && ! -e $1/oracle_ebin ]]
case $4 in
    NativeOracle.accept/0) exit 0 ;;
    NativeOracle.reject/0)
        echo '{"severity":"warning","message":"warning"}' >&2
        echo '{"severity":"error","code":"EXN-CALL","message":"unknown\ncontext","path":["a","b","c","d"]}' >&2
        exit 1 ;;
    NativeOracle.missing/0) exit 1 ;;
    NativeOracle.malformed/0) echo 'bad JSON' >&2; exit 1 ;;
    NativeOracle.crash/0) exit 101 ;;
    NativeOracle.contradiction/0) echo '{"severity":"error","code":"EXN-CALL","message":"failure"}' >&2; exit 0 ;;
    *) exit 2 ;;
esac
SH
printf '%s\n' reject accept >project/entries.txt
printf 'accept\tnative\t\nreject\tEXN-CALL\tunknown | b > c > d\n' >expected
bash "$survey" bash project 2 >actual
diff -u expected actual
for failure in missing malformed crash contradiction; do
    printf '%s\n' accept "$failure" >project/entries.txt
    if bash "$survey" bash project 2 >actual 2>diagnostic; then
        echo "survey accepted $failure" >&2
        exit 1
    fi
    grep -F "survey failed at $failure" diagnostic
    test ! -s actual
done
