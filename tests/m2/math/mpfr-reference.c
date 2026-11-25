#include <inttypes.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include <mpfr.h>

static double from_bits(uint64_t bits) {
    double result;
    memcpy(&result, &bits, sizeof result);
    return result;
}

int main(void) {
    char name[16];
    uint64_t x, y;
    if (mpfr_set_emin(-1073) != 0 || mpfr_set_emax(1024) != 0) {
        return 1;
    }
    mpfr_t a, b, result;
    mpfr_inits2(53, a, b, result, (mpfr_ptr) 0);
    while (scanf("%15s %" SCNx64 " %" SCNx64, name, &x, &y) == 3) {
        mpfr_set_d(a, from_bits(x), MPFR_RNDN);
        mpfr_set_d(b, from_bits(y), MPFR_RNDN);
        int ternary;
#define UNARY(function) if (strcmp(name, #function) == 0) \
            ternary = mpfr_##function(result, a, MPFR_RNDN); else
#define BINARY(function) if (strcmp(name, #function) == 0) \
            ternary = mpfr_##function(result, a, b, MPFR_RNDN); else
        UNARY(acos) UNARY(acosh) UNARY(asin) UNARY(asinh) UNARY(atan) BINARY(atan2)
        UNARY(atanh) UNARY(cos) UNARY(cosh) UNARY(erf) UNARY(erfc) UNARY(exp)
        BINARY(fmod) UNARY(log) UNARY(log2) UNARY(log10) BINARY(pow) UNARY(sin)
        UNARY(sinh) UNARY(sqrt) UNARY(tan) UNARY(tanh)
        if (strcmp(name, "ceil") == 0) {
            ternary = mpfr_ceil(result, a);
        } else if (strcmp(name, "floor") == 0) {
            ternary = mpfr_floor(result, a);
        } else {
            return 2;
        }

        if (mpfr_number_p(result)) {
            mpfr_subnormalize(result, ternary, MPFR_RNDN);
            double rounded = mpfr_get_d(result, MPFR_RNDN);
            uint64_t bits;
            memcpy(&bits, &rounded, sizeof bits);
            printf("%016" PRIx64 "\n", bits);
        } else {
            puts("badarith");
        }
    }
    mpfr_clears(a, b, result, (mpfr_ptr) 0);
    return feof(stdin) ? 0 : 3;
}
