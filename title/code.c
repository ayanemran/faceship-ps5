/* May a title run code it made itself? Four ways to have memory that runs, each tried with a small
   function, then with room for the whole game's. A refusal that arrives as a fault is caught. */
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

int sceKernelMapNamedFlexibleMemory(void **at, size_t bytes, int may, int flags, const char *name);
int sceKernelMprotect(const void *at, size_t bytes, int may);
int sceKernelMunmap(void *at, size_t bytes);
int sceKernelAllocateMainDirectMemory(size_t bytes, size_t align, int kind, int64_t *start);
int sceKernelMapDirectMemory(void **at, size_t bytes, int may, int flags, int64_t start, size_t align);
int sceKernelReleaseDirectMemory(int64_t start, size_t bytes);
int sceKernelJitCreateSharedMemory(const char *name, size_t bytes, int may, int *fd);
int sceKernelJitCreateAliasOfSharedMemory(int fd, int may, int *alias);
int sceKernelJitMapSharedMemory(int fd, int may, void **at);

enum { READ = 1, WRITE = 2, RUN = 4, PAGE = 16384 };
typedef void Say(const char *line);
static void *back[5];
static volatile int caught;
static void fault(int signal) { caught = signal; __builtin_longjmp(back, 1); }

/* What failed first, and with what answer; "" when nothing did. */
static const char *step;
static int answer;
static int no(const char *what, int got) { step = what; answer = got; return got != 0; }

/* Memory of `bytes`: `write` is where to write the code, `run` where it runs. */
static int flexible(size_t bytes, int first, uint8_t **write, uint8_t **run) {
    void *p = 0;
    if (no("asking for memory", sceKernelMapNamedFlexibleMemory(&p, bytes, first, 0, "faceship-code"))) return 0;
    *write = *run = p;
    return 1;
}
static int direct(size_t bytes, uint8_t **write, uint8_t **run) {
    int64_t start = 0; void *p = 0;
    if (no("asking for memory", sceKernelAllocateMainDirectMemory(bytes, 65536, 12, &start))) return 0;
    if (no("placing it", sceKernelMapDirectMemory(&p, bytes, READ | WRITE, 0, start, 65536))) {
        sceKernelReleaseDirectMemory(start, bytes);
        return 0;
    }
    *write = *run = p;
    return 1;
}
static int jit(size_t bytes, uint8_t **write, uint8_t **run) {
    int fd = -1, alias = -1; void *w = 0, *x = 0;
    if (no("asking for code memory", sceKernelJitCreateSharedMemory("faceship-code", bytes, READ | WRITE | RUN, &fd))) return 0;
    if (no("a second view", sceKernelJitCreateAliasOfSharedMemory(fd, READ | WRITE, &alias))) return 0;
    if (no("placing the running view", sceKernelJitMapSharedMemory(fd, READ | RUN, &x))) return 0;
    if (no("placing the writing view", sceKernelJitMapSharedMemory(alias, READ | WRITE, &w))) return 0;
    *write = w; *run = x;
    return 1;
}

static int attempt(int way, size_t bytes) {
    static const uint8_t CODE[] = {0x8d, 0x44, 0x7f, 0x07, 0xc3};  /* return 3 * n + 7 */
    uint8_t *write = 0, *run = 0;
    step = ""; answer = 0; caught = 0;
    if (__builtin_setjmp(back)) { step = "it was stopped by a signal"; answer = caught; return 0; }
    int have = way == 0 ? flexible(bytes, READ | WRITE, &write, &run)
             : way == 1 ? flexible(bytes, READ | WRITE | RUN, &write, &run)
             : way == 2 ? direct(bytes, &write, &run) : jit(bytes, &write, &run);
    if (!have) return 0;
    size_t last = bytes - PAGE;  /* the far end, so that all of it is there */
    memcpy(write, CODE, sizeof CODE);
    memcpy(write + last, CODE, sizeof CODE);
    if ((way == 0 || way == 2) && no("making it runnable", sceKernelMprotect(run, bytes, READ | RUN))) return 0;
    int (*volatile near)(int) = (int (*)(int))(uintptr_t)run;
    int (*volatile far)(int) = (int (*)(int))(uintptr_t)(run + last);
    if (near(5) != 22 || far(11) != 40) { step = "it ran but answered wrong"; return 0; }
    return 1;
}

int title_code_tests(Say *say) {
    static const char *const WAYS[] = {"plain memory, made runnable after", "plain memory, runnable from the start",
                                       "direct memory, made runnable after", "the system's own code memory"};
    static const int SIGNALS[] = {SIGSEGV, SIGBUS, SIGILL, SIGSYS};
    struct sigaction mine, old[4];
    char line[200];
    int good = 0;
    memset(&mine, 0, sizeof mine);
    mine.sa_handler = fault;
    mine.sa_flags = SA_NODEFER;
    for (int i = 0; i < 4; i++) if (sigaction(SIGNALS[i], &mine, &old[i]) != 0) say("info: a fault cannot be caught here");
    for (int way = 0; way < 4; way++) {
        for (int big = 0; big < 2; big++) {
            size_t bytes = big ? (size_t)96 << 20 : 65536;
            snprintf(line, sizeof line, "trying: %s, %s", WAYS[way], big ? "96 MB" : "64 KB");
            say(line);
            if (!attempt(way, bytes)) {
                snprintf(line, sizeof line, "NO: %s: %s (0x%08x)", WAYS[way], step, (unsigned)answer);
                say(line);
                break;
            }
            snprintf(line, sizeof line, "YES: %s, %s: the code ran", WAYS[way], big ? "96 MB" : "64 KB");
            say(line);
            good += !big;
        }
    }
    for (int i = 0; i < 4; i++) sigaction(SIGNALS[i], &old[i], 0);
    return good;
}
