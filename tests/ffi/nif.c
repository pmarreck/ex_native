#include <erl_nif.h>
#include <limits.h>

static ERL_NIF_TERM increment(ErlNifEnv *env, int argc, const ERL_NIF_TERM argv[]) {
    int value;
    if (argc != 1 || !enif_get_int(env, argv[0], &value) || value == INT_MAX) {
        return enif_make_badarg(env);
    }
    return enif_make_int(env, value + 1);
}

static ErlNifFunc exports[] = {{"increment", 1, increment, 0}};

ERL_NIF_INIT(Elixir.ExNativeNifProbe, exports, NULL, NULL, NULL, NULL)
