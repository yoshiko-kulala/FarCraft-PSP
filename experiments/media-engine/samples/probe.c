// PPSSPP only. No firmware, kernel module, or device loader.
#include <pspuser.h>
#include <pspdebug.h>
#include <pspdisplay.h>
#include <stdio.h>
#include <string.h>
#include <stdint.h>

PSP_MODULE_INFO("FarCraftMELab", PSP_MODULE_USER, 1, 0);
PSP_MAIN_THREAD_ATTR(PSP_THREAD_ATTR_USER);
PSP_HEAP_SIZE_KB(128);
PSP_DISABLE_AUTOSTART_PTHREAD();

typedef uint32_t Word;
typedef struct {
    Word sp, entry, gp, core, request, done, proof;
} Mail;
#define MAIL ((volatile Mail *)0xbfc00100)
#define RESET (*(volatile Word *)0xbc10004c)
#define STOP 0xffffffffu
static unsigned char stack[65536] __attribute__((aligned(64)));
extern const Word boot_start[], boot_end[];

static inline void fence(void) {
    __asm__ volatile("sync" ::: "memory");
}
static inline Word read_core(void) {
    Word t;
    __asm__ volatile("mfc0 %0, $22" : "=r"(t));
    return t;
}

typedef struct {
    Word in[32], out[32];
    float scale, value;
} Data;
static Data block __attribute__((aligned(64)));
#define SHARED ((volatile Data *)((uintptr_t)&block | 0x40000000u))

static void compute(volatile Data *p) {
    float sum = 0;
    for (int i = 0; i < 32; ++i) {
        Word n = p->in[i];
        p->out[i] = n * n + 3;
        sum += (float)(int)n * p->scale;
    }
    p->value = sum;
}

// This is entered by the ME only, on its private stack.
static void worker(Word core) {
    volatile Mail *m = MAIL;
    Word last = 0;
    m->core = core;
    for (;;) {
        Word id = m->request;
        if (id == last) continue;
        fence();
        if (id != STOP) compute((volatile Data *)((uintptr_t)&block | 0xa0000000u));
        last = id;
        m->proof = read_core();
        fence();
        m->done = id;
        if (id == STOP) {
            __asm__ volatile(".word 0x70000000");
            for (;;) {}
        }
    }
}

static int wait_for(volatile Word *where, Word value) {
    Word start = sceKernelGetSystemTimeLow();
    while (*where != value) {
        if (sceKernelGetSystemTimeLow() - start > 2000000) return 0;
        sceKernelDelayThread(50);
    }
    fence();
    return 1;
}
static void log_line(const char *line) {
    sceIoWrite(sceKernelStdout(), line, strlen(line));
    pspDebugScreenPrintf("%s", line);
}
static int run(int pass) {
    volatile Mail *m = MAIL;
    if (RESET != 4) return 0;
    volatile Word *boot = (volatile Word *)0xbfc00040;
    for (unsigned i = 0; i < (unsigned)(((uintptr_t)boot_end - (uintptr_t)boot_start) / sizeof(Word)); ++i) boot[i] = boot_start[i];
    m->core = m->request = m->done = m->proof = 0;
    m->sp = (Word)(stack + sizeof(stack) - 32);
    m->entry = (Word)worker;
    Word gp;
    __asm__ volatile("move %0, $gp" : "=r"(gp));
    m->gp = gp;
    sceKernelDcacheWritebackInvalidateAll();
    fence();
    RESET = 0;
    if (!wait_for(&m->core, 1)) return 0;
    volatile Data *p = SHARED;
    for (Word id = 1; id <= 32; ++id) {
        int total = 0;
        for (int i = 0; i < 32; ++i) {
            p->in[i] = id * pass + i;
            total += id * pass + i;
        }
        p->scale = 0.25f;
        fence();
        m->request = id;
        if (!wait_for(&m->done, id)) return 0;
        for (int i = 0; i < 32; ++i) {
            Word n = id * pass + i;
            if (p->out[i] != n * n + 3) return 0;
        }
        if (m->proof != 1 || p->value != total / 4.0f) return 0;
    }
    char msg[120];
    snprintf(msg, sizeof(msg), "ME pass=%d core=%u id22=%u arrays=32 fp=%d\n",
             pass, (unsigned)m->core, (unsigned)m->proof, (int)p->value);
    log_line(msg);
    m->request = STOP;
    if (!wait_for(&m->done, STOP)) return 0;
    RESET = 4;
    return RESET == 4;
}
int main(void) {
    int emu = 0;
    if (sceIoDevctl("emulator:", 3, NULL, 0, &emu, sizeof(emu)) < 0 || emu != 1)
        return 1;
    pspDebugScreenInit();
    log_line("FarCraft / PPSSPP ME lab\n");
    int ok = run(1) && run(2);
    log_line(ok ? "ME OK restart=1 stopped=2\n" : "ME FAIL\n");
    sceDisplayWaitVblankStart();
    sceIoDevctl("emulator:", 0x20, NULL, 0, NULL, 0);
    return !ok;
}
