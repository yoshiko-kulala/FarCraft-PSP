/* Copied to PPSSPP's empty ME boot page + 0x40. No relocations. */
.set noreorder
.text
.global boot_start, boot_end
boot_start:
    lui     $t0, 0xbfc0
    lw      $sp, 0x100($t0)
    lw      $t9, 0x104($t0)
    lw      $gp, 0x108($t0)
    mfc0    $a0, $22
    jr      $t9
     nop
boot_end:
