/* Thread stacks for FaceShip as a title. The console takes a thread's stack from the title's small
   "flexible" budget (about 418 MB free), and FaceShip asks for 2 MB for ordinary threads and far
   more for the game's own. title.sh sends the Rust code's pthread_create here.
   - Up to 2 MB: asked for a little smaller, so that the SDK's platform layer uses its own pool.
   - More: placed here in direct memory, with a strip below it that nothing backs, so running out
     of stack is a crash at once and not damage. A stack is used again after its thread is gone. */
#include <errno.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <ps5platform/libc.h>

struct shm { int64_t direct_start; size_t bytes; };
int ps5_vrange_reserve(size_t bytes, void *hint, size_t alignment, void **base);
int ps5_shm_create(size_t bytes, struct shm *shm);
int ps5_shm_map(const struct shm *shm, size_t offset, size_t bytes, void *address, int protection, unsigned flags, void **view);

#define GUARD ((size_t)64 << 10)
#define KEPT_SECONDS 5 /* a thread still runs a moment on its stack after its function returned */

struct stack { struct stack *next; char *base; size_t bytes; int busy; time_t ended; void *(*start)(void *); void *argument; };
static struct stack *stacks;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static time_t now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec; }

static struct stack *take(size_t bytes) {
    pthread_mutex_lock(&lock);
    struct stack *s = stacks;
    while (s && (s->busy || s->bytes != bytes || now() - s->ended < KEPT_SECONDS)) s = s->next;
    if (s) s->busy = 1;
    pthread_mutex_unlock(&lock);
    if (s) return s;
    struct shm shm = {0};
    void *base = NULL, *view = NULL;
    if (!(s = calloc(1, sizeof *s))) return NULL;
    if (ps5_vrange_reserve(bytes + GUARD, NULL, 0, &base) || ps5_shm_create(bytes, &shm) ||
        ps5_shm_map(&shm, 0, bytes, (char *)base + GUARD, 3, 1, &view)) { free(s); return NULL; }
    s->base = view; s->bytes = bytes; s->busy = 1;
    pthread_mutex_lock(&lock);
    s->next = stacks; stacks = s;
    pthread_mutex_unlock(&lock);
    return s;
}
static void give(struct stack *s, time_t ended) {
    pthread_mutex_lock(&lock); s->ended = ended; s->busy = 0; pthread_mutex_unlock(&lock);
}
static void *run(void *p) {
    struct stack *s = p;
    void *got = s->start(s->argument);
    give(s, now());
    return got;
}

int title_pthread_create(pthread_t *thread, const pthread_attr_t *attributes, void *(*start)(void *), void *argument) {
    size_t bytes = 0; int detach = PTHREAD_CREATE_JOINABLE;
    if (!attributes || pthread_attr_getstacksize(attributes, &bytes)) return pthread_create(thread, attributes, start, argument);
    pthread_attr_getdetachstate(attributes, &detach);
    pthread_attr_t a;
    int e = pthread_attr_init(&a);
    if (e) return e;
    pthread_attr_setdetachstate(&a, detach);
    if (bytes <= PS5_THREAD_STACK_BYTES) {
        pthread_attr_setstacksize(&a, PS5_THREAD_STACK_BYTES - GUARD);
        e = pthread_create(thread, &a, start, argument);
    } else {
        struct stack *s = take((bytes + GUARD - 1) & ~(GUARD - 1));
        if (!s) { pthread_attr_destroy(&a); return EAGAIN; }
        s->start = start; s->argument = argument;
        pthread_attr_setstack(&a, s->base, s->bytes);
        e = pthread_create(thread, &a, run, s);
        if (e) give(s, 0);
    }
    pthread_attr_destroy(&a);
    return e;
}
