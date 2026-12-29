// Deliberately idle user PRX. No threads, hooks, I/O or allocations to outlive stop.
#include <pspuser.h>

PSP_MODULE_INFO("PVLifecycle", PSP_MODULE_USER, 1, 0);

int module_start(SceSize size, void *args) {
    (void)size;
    (void)args;
    return sceKernelDevkitVersion() > 0 ? 0 : 1;
}

int module_stop(SceSize size, void *args) {
    (void)size;
    (void)args;
    return 0;
}
