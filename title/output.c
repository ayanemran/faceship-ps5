/* What Rust prints. It writes to descriptors 1 and 2, which lead nowhere in a title, and the console
   refuses to point them elsewhere. title.sh sends the Rust code's write and writev here: those two
   go to C's stderr, which ps5_klog_capture_stderr has put in the system's log, and to a file. */
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <sys/uio.h>
#include <unistd.h>

#define LOG "/data/faceship/game.log"
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static int file = -1;

static void print(const void *text, size_t bytes) {
    fwrite(text, 1, bytes, stderr);
    pthread_mutex_lock(&lock);
    if (file < 0) rename(LOG, "/data/faceship/game-before.log");  /* the run before's is kept */
    if (file < 0) file = open(LOG, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0666);
    if (file >= 0) (void)write(file, text, bytes);
    pthread_mutex_unlock(&lock);
}
ssize_t title_write(int fd, const void *text, size_t bytes) {
    if (fd != 1 && fd != 2) return write(fd, text, bytes);
    print(text, bytes);
    return (ssize_t)bytes;
}
ssize_t title_writev(int fd, const struct iovec *parts, int count) {
    if (fd != 1 && fd != 2) return writev(fd, parts, count);
    ssize_t all = 0;
    for (int i = 0; i < count; i++) { print(parts[i].iov_base, parts[i].iov_len); all += (ssize_t)parts[i].iov_len; }
    return all;
}
