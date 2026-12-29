/* O32 leaf relay for observation. No bootstrap, MMIO or cache instructions. */
.abicalls
.option pic0
.set noreorder
.text
.globl relay
.ent relay
relay:
    j worker_step
     nop
.end relay
