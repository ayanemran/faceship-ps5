/* What Rust's std names on FreeBSD and the PS5's libraries do not have. */
#include <stddef.h>
#include <pthread.h>
#include <pthread_np.h>
int pthread_setname_np(pthread_t t, const char *name) { pthread_set_name_np(t, name); return 0; }
/* Only std's backtraces walk the loaded objects with this: they come out without symbols.
   libunwind finds this program's unwind tables by the linker script's own symbols. */
int dl_iterate_phdr(int (*cb)(void *, size_t, void *), void *data) { (void)cb; (void)data; return 0; }
/* std asks for the FreeBSD 11 forms by version (stat@FBSD_1.0); the console has only those forms,
   with no version. ps5-link.sh points the versioned names here. */
struct stat; struct dirent; typedef struct _dirdesc DIR;
int stat(const char *, struct stat *); int fstat(int, struct stat *); struct dirent *readdir(DIR *);
int rs_stat(const char *p, struct stat *s) { return stat(p, s); }
int rs_fstat(int f, struct stat *s) { return fstat(f, s); }
struct dirent *rs_readdir(DIR *d) { return readdir(d); }
/* The console refuses the clock_nanosleep system call (ENOSYS, seen on 13.20); it has nanosleep. */
#include <errno.h>
#include <time.h>
int __wrap_clock_nanosleep(clockid_t clock, int flags, const struct timespec *want, struct timespec *left) {
    struct timespec t = *want, now;
    if (flags & 1 /* TIMER_ABSTIME */) {
        if (clock_gettime(clock, &now) != 0) return errno;
        t.tv_sec -= now.tv_sec; t.tv_nsec -= now.tv_nsec;
        if (t.tv_nsec < 0) { t.tv_nsec += 1000000000L; t.tv_sec--; }
        if (t.tv_sec < 0) return 0;
        left = NULL;
    }
    return nanosleep(&t, left) == 0 ? 0 : errno;
}
