#include <pspuser.h>
#include <pspdebug.h>
#include <pspctrl.h>
#include <pspdisplay.h>
#include <pspgu.h>
#include <pspgum.h>
#include <psppower.h>
#include <cstdio>
#include <cstring>
#include <initializer_list>

PSP_MODULE_INFO(PVHello, PSP_MODULE_USER, 1, 0);
PSP_MAIN_THREAD_ATTR(PSP_THREAD_ATTR_USER | PSP_THREAD_ATTR_VFPU);
PSP_HEAP_SIZE_KB(256);
PSP_DISABLE_AUTOSTART_PTHREAD();

#if PV_LINK
// Keep newlib's normal shutdown. Replace only the final return to XMB.
extern "C" void __wrap_sceKernelExitGame() {
    sceKernelSelfStopUnloadModule(1, 0, nullptr);
    sceKernelExitDeleteThread(1);
}
#endif

struct Vertex { unsigned color; float x, y, z; };
alignas(16) static unsigned commands[4096];
static unsigned times[4096];

#if PV_BASELINE
static SceUID result_file = -1;
#endif

static void emit(const char *line) {
#if PV_BASELINE
    if (result_file >= 0) sceIoWrite(result_file, line, std::strlen(line));
#endif
    sceIoWrite(sceKernelStdout(), line, std::strlen(line));
}

static void finish() {
    sceGuFinish();
    sceGuSync(GU_SYNC_FINISH, GU_SYNC_WAIT);
}

static void init() {
    pspDebugScreenInitEx(nullptr, PSP_DISPLAY_PIXEL_FORMAT_8888, 0);
    pspDebugScreenClearLineDisable();
    pspDebugScreenEnableBackColor(0);
    sceGuInit();
    sceGuStart(GU_DIRECT, commands);
    sceGuDrawBuffer(GU_PSM_8888, nullptr, 512);
    sceGuDispBuffer(480, 272, reinterpret_cast<void *>(512 * 272 * 4), 512);
    sceGuOffset(2048 - 240, 2048 - 136);
    sceGuViewport(2048, 2048, 480, 272);
    sceGuScissor(0, 0, 480, 272);
    sceGuEnable(GU_SCISSOR_TEST);
    sceGuShadeModel(GU_SMOOTH);
    for (int matrix : {GU_PROJECTION, GU_VIEW, GU_MODEL}) {
        sceGumMatrixMode(matrix);
        sceGumLoadIdentity();
    }
    finish();
    sceDisplayWaitVblankStart();
    sceGuDisplay(GU_TRUE);
}

static void draw() {
    sceGuStart(GU_DIRECT, commands);
    sceGuClearColor(0xff28170e);
    sceGuClear(GU_COLOR_BUFFER_BIT);
    auto *v = static_cast<Vertex *>(sceGuGetMemory(3 * sizeof(Vertex)));
    v[0] = {0xff97f336, .48f, .60f, .1f};
    v[1] = {0xffffaa34, .10f, -.58f, -.2f};
    v[2] = {0xff5f71ff, .86f, -.58f, .3f};
    sceGumDrawArray(GU_TRIANGLES, GU_COLOR_8888 | GU_VERTEX_32BITF | GU_TRANSFORM_3D,
                    3, nullptr, v);
    finish();
}

int main() {
    init();
    char line[384];
    const int cpu = scePowerGetCpuClockFrequencyInt(), bus = scePowerGetBusClockFrequencyInt();
    const int battery = scePowerGetBatteryLifePercent(), ac = scePowerIsPowerOnline();
    const int charging = scePowerIsBatteryCharging(), temp = scePowerGetBatteryTemp();
    char temp_text[20] = "N/A";
    if (temp >= 0) std::snprintf(temp_text, sizeof temp_text, "%d C", temp);
    const unsigned available = sceKernelTotalFreeMemSize(), largest = sceKernelMaxFreeMemSize();
#if !PV_BASELINE
    emit("PV " PV_RUN " START " PV_BUILD " " PV_GIT "\n");
#endif
#if PV_CAPTURE && PV_LINK
    int previous_mode = 0;
    sceCtrlGetSamplingMode(&previous_mode);
    sceCtrlSetSamplingMode(PSP_CTRL_MODE_ANALOG);
    unsigned seen = 0;
    bool analog = false;
#endif
    const auto start = sceKernelGetSystemTimeWide();
    unsigned elapsed = 0, frames = 0, offset = 0;
    while (elapsed < PV_SECONDS * 1000000u && frames < 4096) {
#if PV_CAPTURE && PV_LINK
        SceCtrlData pad{};
        if (sceCtrlPeekBufferPositive(&pad, 1) > 0) {
            seen |= pad.Buttons & (PSP_CTRL_CROSS | PSP_CTRL_SQUARE);
            analog |= pad.Lx > 223 && pad.Ly < 32;
        }
#endif
        draw();
        pspDebugScreenSetOffset(offset);
        pspDebugScreenSetXY(2, 3);
        pspDebugScreenPrintf("HELLO WORLD   /   FARCRAFT PSP   +   C++\n\n"
            "  BUILD  " PV_BUILD "\n  GIT    " PV_GIT "\n  RUN    " PV_RUN "\n\n"
            "  TIME   %u ms\n  FRAME  %u\n  FPS    %u\n  LAST   %u us\n\n"
            "  FREE   %u B\n  MAX    %u B\n  CPU    %d MHz\n  BUS    %d MHz\n\n"
            "  POWER  %d%%   AC %d   CHG %d\n  TEMP   %s",
            elapsed / 1000, frames, elapsed ? frames * 1000000u / elapsed : 0,
            frames ? times[frames - 1] : 0, available, largest, cpu, bus, battery, ac, charging, temp_text);
        sceDisplayWaitVblankStart();
        offset = reinterpret_cast<unsigned>(sceGuSwapBuffers());
        const unsigned now = sceKernelGetSystemTimeWide() - start;
        times[frames++] = now - elapsed;
        elapsed = now;
    }
#if PV_CAPTURE && !PV_LINK
    sceIoDevctl("emulator:", 0x20, nullptr, 0, nullptr, 0);
#endif
#if PV_CAPTURE && PV_LINK
    sceCtrlSetSamplingMode(previous_mode);
    std::snprintf(line, sizeof line, "PAD " PV_RUN " CROSS=%d SQUARE=%d ANALOG=%d\n",
                  !!(seen & PSP_CTRL_CROSS), !!(seen & PSP_CTRL_SQUARE), analog);
    emit(line);
#endif
    sceGuTerm();
#if PV_BASELINE
    // This separate XMB build writes only after measurement, never overwriting a prior result.
    result_file = sceIoOpen("ef0:/PSP/GAME/PVPROBE/RESULT.TXT",
                            PSP_O_WRONLY | PSP_O_CREAT | PSP_O_EXCL, 0600);
    emit("PV " PV_RUN " START " PV_BUILD " " PV_GIT "\n");
#endif
    for (unsigned i = 0; i < frames;) {
        int n = std::snprintf(line, sizeof line, "PV " PV_RUN " US");
        for (int j = 0; j < 24 && i < frames; ++j)
            n += std::snprintf(line + n, sizeof line - n, " %u", times[i++]);
        std::strcpy(line + n, "\n");
        emit(line);
    }
    std::snprintf(line, sizeof line, "PV " PV_RUN " END %u %u %u %u %d %d %d %d %d %d\n",
        frames, elapsed, available, largest, cpu, bus, battery, ac, charging, temp);
    emit(line);
#if PV_BASELINE
    if (result_file >= 0) sceIoClose(result_file);
#endif
    return 0;
}
