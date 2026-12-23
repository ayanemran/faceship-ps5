/* System functions that Rust's std or the driver names and the PS5 does not give a title. Without
   an answer here the link fails, or the first call jumps to address 0. title.sh binds NAME to
   title_NAME for each NO(NAME) and YES(NAME) line. */
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>
/* Refused: a title is one process with one user, and its folders hold no links. */
#define NO(name) long title_##name(void) { errno = ENOSYS; return -1; }
#define YES(name) title_##name

NO(killpg)
NO(setgid)
NO(getpeereid)
NO(mkfifo)
NO(chown)
NO(chroot)
NO(fchown)
NO(fork)
NO(lchown)
NO(linkat)
NO(mkstemp)
NO(readlink)
NO(setpgid)
NO(setsid)
NO(symlink)
NO(symlinkat)
mode_t YES(umask)(mode_t mask) { (void)mask; return 022; }
/* The random numbers of secure connections: the kernel's own, and an error rather than poor ones.
   (libSceRandom links, but is not loaded for a title: a call into it jumps to address 0.) */
#include <sys/types.h>
#include <sys/sysctl.h>
long YES(getrandom)(void *to, unsigned long size, unsigned flags) {
    int name[2] = {CTL_KERN, KERN_ARND};
    size_t got = size > 64 ? 64 : size, asked = got;
    (void)flags;
    if (sysctl(name, 2, to, &got, 0, 0) != 0) return -1;
    if (asked != 0 && got == 0) { errno = EIO; return -1; }
    return (long)got;
}
const char *YES(gai_strerror)(int code) { (void)code; return "address lookup failed"; }

int YES(lstat)(const char *path, struct stat *out) { return stat(path, out); }
int YES(pipe2)(int fds[2], int flags) {
    if (pipe(fds) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        if (flags & O_CLOEXEC) fcntl(fds[i], F_SETFD, FD_CLOEXEC);
        if (flags & O_NONBLOCK) fcntl(fds[i], F_SETFL, O_NONBLOCK);
    }
    return 0;
}
int YES(accept4)(int s, struct sockaddr *a, socklen_t *n, int flags) {
    int fd = accept(s, a, n);
    if (fd >= 0 && (flags & SOCK_CLOEXEC)) fcntl(fd, F_SETFD, FD_CLOEXEC);
    if (fd >= 0 && (flags & SOCK_NONBLOCK)) fcntl(fd, F_SETFL, O_NONBLOCK);
    return fd;
}
