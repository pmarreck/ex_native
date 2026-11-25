#include <stdint.h>

static int32_t sequence;

int32_t shared_adjust(int32_t value) {
    return base_increment + value + ++sequence;
}

struct shared_stats {
    double weight;
    int64_t count;
};

struct shared_stats shared_record(struct shared_stats input) {
    input.weight *= 2.0;
    input.count += 17;
    return input;
}

int32_t shared_callback(int32_t (*callback)(void *, int32_t), void *context, int32_t value) {
    return base_increment + callback(context, value);
}
