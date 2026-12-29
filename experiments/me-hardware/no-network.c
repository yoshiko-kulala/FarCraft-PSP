// PPSSPP ONLY. No game or debugger ports. Restrict only this child and its threads.
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <stdlib.h>
#include <errno.h>
#define DENY(n) BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_##n, 0, 1), BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EPERM)
int main(int argc,char **argv){
    struct sock_filter code[]={
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(struct seccomp_data,nr)),
        DENY(socket), DENY(connect), DENY(bind), DENY(listen),
        BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)
    };
    struct sock_fprog rules={sizeof(code)/sizeof(code[0]),code};
    if(argc<2 || !getenv("PPSSPP_REAL") || prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0)
       || prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&rules)) return 125;
    argv[0]=getenv("PPSSPP_REAL");
    execv(argv[0],argv);
    return 126;
}
