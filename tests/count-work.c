/* count-work REPORT COMMAND [ARG...]: runs COMMAND and appends to REPORT the
 * user-space instructions it and every process it starts retired, a count
 * that the load on the machine does not change, for the checks' work
 * budgets (docs/plan_context/work-budgets.md). The kernel counts them
 * (perf_event_open, which kernel.perf_event_paranoid 2 or less allows for
 * one's own processes) from the command's exec, through the processes and
 * threads it starts, until it ends. Exits with the command's status, or 128
 * plus the signal that ended it, as a shell reports it; 125 when it cannot
 * count, 126 or 127 when it cannot run the command. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/perf_event.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int fail(const char *what) {
    fprintf(stderr, "count-work: %s: %s\n", what, strerror(errno));
    return 125;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: count-work REPORT COMMAND [ARG...]\n");
        return 125;
    }
    int sync[2];
    if (pipe2(sync, O_CLOEXEC) != 0) return fail("pipe");
    pid_t child = fork();
    if (child < 0) return fail("fork");
    if (child == 0) {
        char byte;
        close(sync[1]);
        /* Wait until the counter is attached; a closed pipe means it never was. */
        if (read(sync[0], &byte, 1) != 1) _exit(125);
        execvp(argv[2], argv + 2);
        fprintf(stderr, "count-work: cannot run %s: %s\n", argv[2], strerror(errno));
        _exit(errno == ENOENT ? 127 : 126);
    }
    close(sync[0]);

    struct perf_event_attr attr;
    memset(&attr, 0, sizeof attr);
    attr.type = PERF_TYPE_HARDWARE;
    attr.size = sizeof attr;
    attr.config = PERF_COUNT_HW_INSTRUCTIONS;
    /* A control replaces the event to show that a counter the kernel refuses
     * fails the run instead of going uncounted. */
    const char *event = getenv("COUNT_WORK_EVENT");
    if (event != NULL) attr.config = strtoull(event, NULL, 0);
    attr.read_format = PERF_FORMAT_TOTAL_TIME_ENABLED | PERF_FORMAT_TOTAL_TIME_RUNNING;
    attr.disabled = 1;
    attr.inherit = 1;
    attr.exclude_kernel = 1;
    attr.exclude_hv = 1;
    attr.enable_on_exec = 1;
    int counter = (int)syscall(SYS_perf_event_open, &attr, child, -1, -1, PERF_FLAG_FD_CLOEXEC);
    if (counter < 0) {
        int error = errno;
        kill(child, SIGKILL);
        waitpid(child, NULL, 0);
        errno = error;
        return fail("cannot count instructions (perf_event_open; kernel.perf_event_paranoid "
                    "must be 2 or less)");
    }
    if (write(sync[1], "x", 1) != 1) return fail("cannot start the command");
    close(sync[1]);

    int status;
    while (waitpid(child, &status, 0) < 0) {
        if (errno != EINTR) return fail("waitpid");
    }
    uint64_t values[3];
    if (read(counter, values, sizeof values) != (ssize_t)sizeof values) return fail("read counter");
    /* A counter the kernel time-shared with others gives an estimate, not a count. */
    if (values[2] != values[1]) {
        fprintf(stderr, "count-work: the instruction counter ran %llu of %llu ns, so its count "
                        "is an estimate\n",
                (unsigned long long)values[2], (unsigned long long)values[1]);
        return 125;
    }
    FILE *report = fopen(argv[1], "a");
    if (report == NULL) return fail(argv[1]);
    if (fprintf(report, "instructions\t%llu\n", (unsigned long long)values[0]) < 0 ||
        fclose(report) != 0)
        return fail(argv[1]);
    if (WIFEXITED(status)) return WEXITSTATUS(status);
    if (WIFSIGNALED(status)) return 128 + WTERMSIG(status);
    return 125;
}
