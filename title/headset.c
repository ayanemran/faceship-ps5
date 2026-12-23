/* The headset, in the titles made for it (title.sh vrgame, built with HEADSET=1, which is played in
   nothing else; every other FaceShip, HEADSET=2, where VR mode in the settings says): PS5XR, an OpenXR
   runtime from Ghost-VR, is linked in. Every other title says it has none. FaceShip asks here
   (crates/xr/src/loader.rs); title/exit.c ends the headset before the title ends, as the console's
   head tracker faults if it is still running then. */
typedef void (*function)(void);
#ifndef HEADSET
int title_headset_kind(void) { return 0; }
function title_headset(void) { return 0; }
int title_headset_ready(void) { return 0; }
void title_headset_end(void) {}
#else
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "ps5xr_host.h"
#include "psvr2.h"

#define LOG "/data/faceship/headset.log"
size_t ps5xr_log_tail(char *to, size_t size);
XrResult XRAPI_CALL xrGetInstanceProcAddr(XrInstance instance, const char *name, PFN_xrVoidFunction *found);

int title_headset_kind(void) { return HEADSET; }

static atomic_int asked, ending, ended;

static void keep_log(void) {
    static char text[65536];
    static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
    pthread_mutex_lock(&lock);
    size_t n = ps5xr_log_tail(text, sizeof text);
    FILE *f = fopen(LOG, "w");
    if (f) { fwrite(text, 1, n < sizeof text ? n : sizeof text, f); fclose(f); }
    pthread_mutex_unlock(&lock);
}
static void *keeper(void *unused) {
    while (!atomic_load(&ending)) { keep_log(); sleep(3); }
    return unused;
}
static void set_up(void) {
    static const ps5xr_host_config host = {.config_path = "/app0/ps5xr.ini",
        .host_owns_dualsense = 1 /* FaceShip reads it itself */};
    /* The headset at 120 Hz with a new picture every second time (PS5XR's lock): the game
       makes 60 a second. Said here, as PS5XR would sooner go by what it learned of a run before. */
    setenv("PW_PS5XR_REFRESH", "120", 1);
    setenv("PW_PS5XR_LOCK", "60", 1);
    /* Pictures of 2380x2428 an eye, not 3400x3468: two of those took the card 27 ms, and there are 16.7. */
    setenv("PW_PS5XR_RENDER_SCALE", "0.7", 1);
    /* No debug server: PS5XR's listens to the whole network. */
    setenv("PW_PS5XR_DEBUG_PORT", "0", 1);
    rename(LOG, "/data/faceship/headset-before.log");
    ps5xr_set_host(&host);
    atomic_store(&asked, 1);
    pthread_t thread;
    if (!pthread_create(&thread, NULL, keeper, NULL)) pthread_detach(thread);
}
function title_headset(void) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, set_up);
    return (function)xrGetInstanceProcAddr;
}

static void *shut(void *unused) { ps5xr_host_shutdown(); atomic_store(&ended, 1); return unused; }
/* From a thread of its own: were it to hang, the title would still end. */
void title_headset_end(void) {
    if (!atomic_load(&asked)) return;
    if (!atomic_exchange(&ending, 1)) {
        pthread_t thread;
        if (pthread_create(&thread, NULL, shut, NULL)) shut(NULL); else pthread_detach(thread);
    }
    for (int i = 0; i < 500 && !atomic_load(&ended); i++) usleep(10000);
    keep_log();
}

/* Whether the headset just found is on. The console opens one that is off as well (status 2, not 0), and then
   covers the game with a message that a headset is needed. If it is off, PS5XR is ended here, and FaceShip plays on the TV. */
int title_headset_ready(void) {
    psvr2_info info;
    memset(&info, 0, sizeof info);
    psvr2_get_info(&info);
    if (info.status == 0) return 1;
    title_headset_end();
    static struct { char reserved[45], message[3075]; } note;
    snprintf(note.message, sizeof note.message, "The PSVR2 is off, so FaceShip plays on the TV.");
    int sceKernelSendNotificationRequest(int, void *, size_t, int);
    sceKernelSendNotificationRequest(0, &note, sizeof note, 0);
    return 0;
}
#endif
