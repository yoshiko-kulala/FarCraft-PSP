/* Artificial offsets for disassembly only. No PRX module header or valid entry. */
SECTIONS {
  . = 0x1000;
  .text : { *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.* .sdata .sdata.*) }
  .bss : { *(.bss .bss.* .sbss .sbss.* COMMON) }
  .warning 0 (INFO) : { KEEP(*(.warning)) }
  ASSERT(SIZEOF(.text) < 0x1000, "large text")
}
