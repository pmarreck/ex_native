#define _GNU_SOURCE
#include <arpa/inet.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static int (*system_bind)(int, const struct sockaddr *, socklen_t);
static pthread_once_t initialize = PTHREAD_ONCE_INIT;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static in_port_t first_port;
static unsigned int loopback_binds;
static bool reused;

static void find_bind(void)
{
    system_bind = dlsym(RTLD_NEXT, "bind");
}

static void report(const char *path, const char *step, in_port_t port)
{
    int output = open(path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (output >= 0) {
        dprintf(output, "%s\t%d\t%u\n", step, (int)getpid(), (unsigned)ntohs(port));
        close(output);
    }
}

int bind(int fd, const struct sockaddr *address, socklen_t length)
{
    pthread_once(&initialize, find_bind);
    if (!system_bind) {
        errno = ENOSYS;
        return -1;
    }

    const char *receipt = getenv("EXN_REUSE_LOOPBACK_RECEIPT");
    if (!receipt || !address || length < sizeof(struct sockaddr_in)) {
        return system_bind(fd, address, length);
    }

    struct sockaddr_in requested;
    memcpy(&requested, address, sizeof(requested));
    if (requested.sin_family != AF_INET || requested.sin_port != 0 ||
        requested.sin_addr.s_addr != htonl(INADDR_LOOPBACK)) {
        return system_bind(fd, address, length);
    }

    const char *selected = getenv("EXN_REUSE_LOOPBACK_REFERENCE");
    unsigned long reference = selected ? strtoul(selected, NULL, 10) : 1;
    pthread_mutex_lock(&lock);
    loopback_binds++;
    if (first_port && !reused) {
        requested.sin_port = first_port;
        if (system_bind(fd, (const struct sockaddr *)&requested, sizeof(requested)) == 0) {
            reused = true;
            report(receipt, "reused", first_port);
            pthread_mutex_unlock(&lock);
            return 0;
        }
    }

    int result = system_bind(fd, address, length);
    int saved_errno = errno;
    if (result == 0 && loopback_binds == reference) {
        socklen_t bound_length = sizeof(requested);
        if (getsockname(fd, (struct sockaddr *)&requested, &bound_length) == 0) {
            first_port = requested.sin_port;
            report(receipt, "first", first_port);
        }
    }
    pthread_mutex_unlock(&lock);
    errno = saved_errno;
    return result;
}
