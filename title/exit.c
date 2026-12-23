/* A title that calls exit() is shown as crashed. It asks the system to close it instead, which
   happens a moment later. title.sh binds exit and _exit to this for FaceShip, which ends the
   program from many places. */
int sceSystemServiceLoadExec(const char *path, const char *const *argv);
int sceKernelUsleep(unsigned microseconds);
int sceKernelDebugOutText(int channel, const char *text);
void title_headset_end(void);  /* title/headset.c */
static int again;
/* FaceShip's settings menu can restart the game: the same title is opened again once this one ends. */
void title_restart(void) { again = 1; }
__attribute__((noreturn)) void title_exit(int status) {
    title_headset_end();
    if (again) {
        sceKernelDebugOutText(0, "[faceship] FaceShip opens again\n");
        if (sceSystemServiceLoadExec("/app0/eboot.bin", 0) == 0)
            for (;;) sceKernelUsleep(100000);
        sceKernelDebugOutText(0, "[faceship] the console would not open it again\n");
    }
    sceKernelDebugOutText(0, status ? "[faceship] FaceShip ends with an error\n" : "[faceship] FaceShip ends\n");
    sceSystemServiceLoadExec("exit", 0);
    for (;;) sceKernelUsleep(100000);
}
__attribute__((noreturn)) void catchReturnFromMain(int status) { title_exit(status); }
