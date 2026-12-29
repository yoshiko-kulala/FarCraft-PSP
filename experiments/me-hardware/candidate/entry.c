// NOT TESTED ON HARDWARE / DO NOT DEPLOY. No C runtime, device I/O or ME loader.
#include <pspkernel.h>

#if !defined(STAGE) || STAGE < 0 || STAGE > 10
#error missing or invalid stage
#endif
PSP_MODULE_INFO("FC_" LABEL "_BLOCKED", PSP_MODULE_USER, 1, 0);
const char warning[] = "NOT TESTED ON HARDWARE / DO NOT DEPLOY / " LABEL
#if STAGE == 0
    " CPU ONLY";
#else
    " DISABLED / NO ME BACKEND";
#endif

#if STAGE == 0
// Only a separate user thread may request self-stop. No exit-game fallback.
// The delay is scheduling slack, not evidence of module start completion.
static int finish(SceSize size, void *args) {
    (void)size;
    (void)args;
    int status = sceKernelDelayThread(250000);
    if (status >= 0)
        status = sceKernelSelfStopUnloadModule(1, 0, NULL);
    // Returning here is a failure. Keep the module, never retry or reset.
    return sceKernelExitDeleteThread(status < 0 ? status : -1);
}
#endif

int module_start(SceSize size, void *args) {
    (void)size;
    (void)args;
#if STAGE == 0
    SceUID id = sceKernelCreateThread("FC_T00_finish", finish, 0x20, 16384,
                                     PSP_THREAD_ATTR_USER, NULL);
    if (id < 0)
        return 1;
    if (sceKernelStartThread(id, 0, NULL) < 0) {
        // Never return a nonresident request if we could not retire the thread.
        return sceKernelDeleteThread(id) < 0 ? 0 : 1;
    }
    return 0;
#else
    // No worker boot, allocation, imports or configuration switch in T01..T10.
    return 1;
#endif
}
