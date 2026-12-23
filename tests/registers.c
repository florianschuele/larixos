// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that checks whether interrupts leave the registers of the interrupted
// code unchanged. The build links it in place of kernel/main.c.

#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"

#define ALL_REGISTERS \
    "rax, rbx, rcx, rdx, rsi, rdi, rbp, r8, r9, r10, r11, r12, r13, r14, r15"

// Fills all registers with different values, waits for three interrupts and
// compares. The values are negative, so that all 64 bits matter.
static uint64_t count_changed_registers(void)
{
    static uint64_t changed;
    __asm__ volatile(
        "pushq %%rbp\n"
        ".set value, -1\n"
        ".irp name, " ALL_REGISTERS "\n"
        "    movq $value, %%\\name\n"
        "    .set value, value - 1\n"
        ".endr\n"
        "hlt\n hlt\n hlt\n"
        ".set value, -1\n"
        ".irp name, " ALL_REGISTERS "\n"
        "    cmpq $value, %%\\name\n"
        "    je 1f\n"
        "    incq %0\n"
        "1:\n"
        "    .set value, value - 1\n"
        ".endr\n"
        "popq %%rbp\n"
        : "+m"(changed)
        :
        : "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12",
          "r13", "r14", "r15", "cc", "memory");
    return changed;
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    arch_interrupts_init(info);

    uint64_t before = arch_uptime_ms();
    kernel_unlock();
    uint64_t changed = count_changed_registers();
    kernel_lock();
    kprintf("%s\n", arch_uptime_ms() > before ? "Time passed" : "Time stands still");
    kprintf("%lu registers changed\n", changed);
    kprintf("The system is halted\n");
    arch_halt();
}
