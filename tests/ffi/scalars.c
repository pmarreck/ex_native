#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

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

struct exn_pair {
    double weight;
    uint64_t index;
};

struct exn_window {
    uint32_t id;
    int32_t samples[3];
    float scale;
    uint64_t mask;
};

struct exn_pair exnative_fixture_pair(struct exn_pair input) {
    input.weight *= 2.0;
    input.index -= 7;
    return input;
}

struct exn_window exnative_fixture_window(struct exn_window input, uint32_t offset) {
    struct exn_window result = {
        input.id + offset,
        {input.samples[2], input.samples[1] * 2, input.samples[0]},
        input.scale + 0.5f,
        ~input.mask,
    };
    return result;
}

int32_t exnative_fixture_array(const int32_t values[static 4], int32_t offset) {
    return values[0] + 2 * values[1] + 3 * values[2] + 4 * values[3] + offset;
}

struct exn_handle {
    int32_t value;
};

static int32_t active_handles;

struct exn_handle *exnative_fixture_open(int32_t value) {
    if (value < 0) {
        return NULL;
    }
    struct exn_handle *handle = malloc(sizeof *handle);
    if (handle != NULL) {
        handle->value = value;
        ++active_handles;
    }
    return handle;
}

int32_t exnative_fixture_update(struct exn_handle *handle, int32_t increment) {
    handle->value += increment;
    return handle->value;
}

void exnative_fixture_close(struct exn_handle *handle) {
    --active_handles;
    free(handle);
}

int32_t exnative_fixture_live(void) {
    return active_handles;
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
    struct exn_pair pair = exnative_fixture_pair((struct exn_pair){-1.25, UINT64_MAX});
    printf("%.1f\n%" PRIu64 "\n", pair.weight, pair.index);
    struct exn_window window = exnative_fixture_window(
        (struct exn_window){17, {-2147483647, -7, 2147483647}, 1.0f, 0}, 6
    );
    printf("%" PRIu32 "\n%" PRId32 "\n%" PRId32 "\n%" PRId32 "\n%.1f\n%" PRIu64 "\n",
        window.id, window.samples[0], window.samples[1], window.samples[2], window.scale, window.mask);
    const int32_t values[] = {-13, 0, 17, 9};
    printf("%" PRId32 "\n", exnative_fixture_array(values, 7));
    printf("%" PRId32 "\n", exnative_fixture_live());
    struct exn_handle *handle = exnative_fixture_open(42);
    if (handle == NULL) {
        return 1;
    }
    printf("%" PRId32 "\n", exnative_fixture_update(handle, 7));
    exnative_fixture_close(handle);
    printf("%" PRId32 "\n", exnative_fixture_live());
    handle = exnative_fixture_open(17);
    if (handle == NULL) {
        return 1;
    }
    exnative_fixture_close(handle);
    printf("%" PRId32 "\n", exnative_fixture_live());

    handle = exnative_fixture_open(19);
    if (handle == NULL) {
        return 1;
    }
    exnative_fixture_close(handle);
    printf("%" PRId32 "\n", exnative_fixture_live());
}
#endif
