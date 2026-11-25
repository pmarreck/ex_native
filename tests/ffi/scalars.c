#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

static int32_t stored_value;

int32_t exnative_fixture_i32(int32_t value, int32_t offset) {
    return value + offset;
}

int64_t exnative_fixture_i64(int64_t value) {
    return value + INT64_C(71);
}

uint32_t exnative_fixture_u32(uint32_t value) {
    return value - UINT32_C(1);
}

uint64_t exnative_fixture_u64(uint64_t value) {
    return value - UINT64_C(1);
}

float exnative_fixture_float(float value) {
    return value * 2.0f;
}

double exnative_fixture_double(double value) {
    return value + 0.5;
}

void exnative_fixture_store(int32_t value) {
    stored_value = value;
}

int32_t exnative_fixture_load(void) {
    return stored_value;
}

#ifdef EXN_C_ORACLE
int main(void) {
    printf("%" PRId32 "\n", exnative_fixture_i32(INT32_MIN, 17));
    printf("%" PRId64 "\n", exnative_fixture_i64(INT64_MIN));
    printf("%" PRIu32 "\n", exnative_fixture_u32(UINT32_MAX));
    printf("%" PRIu64 "\n", exnative_fixture_u64(UINT64_MAX));
    printf("%.1f\n", exnative_fixture_float(-1.25f));
    printf("%.2f\n", exnative_fixture_double(-6.25));
    exnative_fixture_store(93);
    printf("%" PRId32 "\n", exnative_fixture_load());
}
#endif
