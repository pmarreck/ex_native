#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <unistd.h>

int32_t exnative_touch_protected_page(void) {
    if (prctl(PR_SET_DUMPABLE, 0L, 0L, 0L, 0L) == -1) {
        perror("prctl");
        return -1;
    }
    long page_size = sysconf(_SC_PAGESIZE);
    if (page_size <= 0) {
        perror("sysconf");
        return -1;
    }
    void *page = mmap(NULL, (size_t)page_size, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (page == MAP_FAILED) {
        perror("mmap");
        return -1;
    }
    int32_t value = *(volatile unsigned char *)page;
    munmap(page, (size_t)page_size);
    return value;
}
