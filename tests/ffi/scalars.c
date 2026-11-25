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

uint32_t exnative_fixture_bytes(
    const uint8_t *left, size_t left_len, uint32_t initial,
    const uint8_t *right, size_t right_len
) {
    uint32_t result = initial;
    for (size_t i = 0; i < left_len; ++i) {
        result += left[i];
    }
    for (size_t i = 0; i < right_len; ++i) {
        result += right[i] * 3u;
    }
    return result;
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
    uint8_t all_bytes[256];
    for (size_t i = 0; i < sizeof all_bytes; ++i) {
        all_bytes[i] = (uint8_t)i;
    }
    const uint8_t slice[] = {17, 0, 255};
    printf("%" PRIu32 "\n", exnative_fixture_bytes(all_bytes, sizeof all_bytes, 7, slice, sizeof slice));
    printf("%" PRIu32 "\n", exnative_fixture_bytes(slice, 0, 5, slice, 0));
    printf("%" PRIu32 "\n", exnative_fixture_bytes(slice, 1, 0, slice, 0) * 4);
}
#endif
