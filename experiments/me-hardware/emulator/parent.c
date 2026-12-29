// PPSSPP ONLY. Emulated loader study. Never run on hardware.
#include <pspkernel.h>
PSP_MODULE_INFO("PPSSPP_ONLY_PARENT", PSP_MODULE_USER, 1, 0);

#define SAY(text) sceIoWrite(1, text "\n", sizeof(text))
static int present(SceUID id) {
    SceUID ids[96];
    int n = -1;
    if (sceKernelGetModuleIdList(ids, sizeof(ids), &n) < 0 || n <= 0 || n > 96)
        return -1;
    for (int j=0; j<n; ++j)
        if (id == ids[j])
            return 1;
    return 0;
}
static int check(SceSize size, void *args) {
    (void)size; (void)args;
    int emulator = 0;
    if (sceIoDevctl("emulator:", 3, NULL, 0, &emulator, 4) < 0 || emulator != 1)
        return -1;
    for (int i=0; i<4; ++i) {
        SceSize free = sceKernelTotalFreeMemSize(), largest = sceKernelMaxFreeMemSize();
        SceUID id = sceKernelLoadModule("ms0:/probe.prx", 0, NULL);
        if (id < 0) { SAY("HLE STOP load"); break; }
        if (present(id) != 1) { SAY("HLE STOP list-before"); break; }
        int status = -1;
        int rc = sceKernelStartModule(id, 0, NULL, &status, NULL);
        if (rc < 0 || status != 0) { SAY("HLE STOP start"); break; }
        SAY("HLE START");
        if (sceKernelDelayThread(700000)<0 || present(id) != 0) { SAY("HLE STOP list-after"); break; }
        if (sceKernelTotalFreeMemSize()!=free || sceKernelMaxFreeMemSize()!=largest) {
            SAY("HLE STOP memory"); break;
        }
        SAY("HLE RELEASED");
    }
    SAY("HLE PARENT END");
    sceKernelExitGame(); // Only the PPSSPP host harness.
    return 0;
}
int module_start(SceSize size, void *args) {
    (void)size; (void)args;
    SceUID id = sceKernelCreateThread("fc_parent", check, 0x20, 16384, PSP_THREAD_ATTR_USER, NULL);
    return id < 0 || sceKernelStartThread(id, 0, NULL) < 0;
}
