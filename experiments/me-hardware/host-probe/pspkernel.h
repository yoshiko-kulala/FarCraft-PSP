// PC-only mock declarations. Not an SDK header.
#include <stddef.h>
#define PSP_MODULE_INFO(...)
#define PSP_THREAD_ATTR_USER 1
typedef unsigned int SceSize;
typedef int SceUID;
typedef int (*Entry)(SceSize,void *);
int sceKernelDelayThread(int);
int sceKernelSelfStopUnloadModule(int,SceSize,void *);
int sceKernelExitDeleteThread(int);
int sceKernelCreateThread(const char *,Entry,int,int,int,void *);
int sceKernelStartThread(int,SceSize,void *);
int sceKernelDeleteThread(int);
