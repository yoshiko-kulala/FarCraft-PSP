// Compile the exact T00 logic against a finite, in-process call recorder.
#include <assert.h>
#include <setjmp.h>
#include <string.h>
#include "pspkernel.h"
#define STAGE 0
#define LABEL "T00-MOCK"
#include "../candidate/entry.c"
static char events[16];
static int n, scenario;
static Entry entry;
static jmp_buf ended;
static void record(char c) {
    assert(n < 15);
    events[n++] = c;
    events[n] = 0;
}
int sceKernelCreateThread(const char *name,Entry f,int priority,int stack,int attr,void *opt) {
    assert(name && priority==32 && stack==16384 && attr==1 && !opt);
    entry=f;
    record('C');
    return scenario==1?-1:42;
}
int sceKernelStartThread(int id,SceSize nbytes,void *args) {
    assert(id==42 && !nbytes && !args);
    record('S');
    return scenario==2 || scenario==3 ? -2:0;
}
int sceKernelDeleteThread(int id) {
    assert(id==42);
    record('D');
    return scenario==3?-3:0;
}
int sceKernelDelayThread(int us) {
    assert(us==250000);
    record('W');
    return scenario==4?-4:0;
}
int sceKernelSelfStopUnloadModule(int x,SceSize len,void *arg) {
    assert(x==1 && len==0 && !arg);
    record('U');
    if (!scenario)
        longjmp(ended,1);
    return scenario==5?-5:0;
}
int sceKernelExitDeleteThread(int status) {
    assert(status<0);
    record('E');
    return status;
}
int main(void) {
    const char *expected[]={"CSWU","C","CSD","CSD","CSWE","CSWUE","CSWUE"};
    for (scenario=0;scenario<7;scenario++) {
        n=0;
        int rc=module_start(0,NULL);
        assert(rc==(scenario==1 || scenario==2));
        if ((scenario==0 || scenario>=4) && setjmp(ended)==0)
            assert(entry(0,NULL)<0);
        assert(!strcmp(events,expected[scenario]));
    }
}
