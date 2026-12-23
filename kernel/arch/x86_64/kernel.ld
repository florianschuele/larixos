/* Copyright 2026 Florian Schuele
   SPDX-License-Identifier: Apache-2.0 */

ENTRY(boot_start)

/* Each segment starts on its own page, so that it can have its own access
   rights: no memory is both writable and executable. */
PHDRS
{
    text   PT_LOAD FLAGS(5); /* read, execute */
    rodata PT_LOAD FLAGS(4); /* read */
    data   PT_LOAD FLAGS(6); /* read, write */
}

SECTIONS
{
    /* The top 2 GiB of the address space. The Limine boot protocol requires
       it, and -mcmodel=kernel relies on it. */
    . = 0xffffffff80000000;

    kernel_code = .;
    .text : { *(.text .text.*) } :text

    . = ALIGN(4096);
    kernel_constants = .;
    .rodata : { *(.rodata .rodata.*) } :rodata

    . = ALIGN(4096);
    kernel_data = .;
    .data : { *(.data .data.*) } :data
    .bss : { *(.bss .bss.*) } :data
    . = ALIGN(4096);
    kernel_end = .;

    /DISCARD/ : { *(.comment) *(.note .note.*) *(.eh_frame .eh_frame.*) }
}
