// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "user.h"

#include <stdint.h>

#include "arch.h"
#include "gdt.h"
#include "lock.h"
#include "msr.h"

// Numbers of the registers.
#define EFER 0xc0000080
#define STAR 0xc0000081   // Segments for system calls.
#define LSTAR 0xc0000082  // Address to jump to.
#define SFMASK 0xc0000084 // Flags to clear.
#define KERNEL_GS_BASE 0xc0000102

enum { SYSTEM_CALLS_ON = 1 << 0 }; // In EFER.

enum {
    FLAG_TRAP = 1 << 8,
    FLAG_INTERRUPTS = 1 << 9,
    FLAG_DIRECTION = 1 << 10,
    FLAG_ACCESS = 1 << 18,
    FLAG_ALWAYS_SET = 1 << 1,
};

// A system call does not switch to another stack by itself. syscall_entry in
// interrupt_stubs.S finds the right one here. Each CPU core has its own.
static struct {
    uint64_t kernel_stack;
    uint64_t user_stack; // Only used for a moment.
} cores[ARCH_MOST_CPUS];

extern const char syscall_entry[];

void user_init(void)
{
    write_msr(EFER, read_msr(EFER) | SYSTEM_CALLS_ON);
    write_msr(STAR, (uint64_t)KERNEL_CODE << 32);
    write_msr(LSTAR, (uintptr_t)syscall_entry);
    write_msr(SFMASK, FLAG_TRAP | FLAG_INTERRUPTS | FLAG_DIRECTION | FLAG_ACCESS);
    write_msr(KERNEL_GS_BASE, (uintptr_t)&cores[gdt_cpu()]);

    // Allows floating-point instructions, both the older ones and SSE.
    enum { CR0_WAIT = 1 << 1, CR0_REPORT_ERRORS = 1 << 5 };
    enum { CR4_SSE = 1 << 9, CR4_REPORT_SSE_ERRORS = 1 << 10 };
    uint64_t cr0;
    __asm__ volatile("movq %%cr0, %0" : "=r"(cr0));
    __asm__ volatile("movq %0, %%cr0" : : "r"(cr0 | CR0_WAIT | CR0_REPORT_ERRORS));
    uint64_t cr4;
    __asm__ volatile("movq %%cr4, %0" : "=r"(cr4));
    __asm__ volatile("movq %0, %%cr4" : : "r"(cr4 | CR4_SSE | CR4_REPORT_SSE_ERRORS));
}

void arch_float_prepare(void *state)
{
    // The usual settings: normal precision, and errors lead to special results
    // instead of exceptions.
    uint8_t *bytes = state;
    *(uint16_t *)bytes = 0x37f;
    *(uint32_t *)(bytes + 24) = 0x1f80;
}

void arch_float_save(void *state)
{
    __asm__ volatile("fxsave64 (%0)" : : "r"(state) : "memory");
}

void arch_float_load(const void *state)
{
    __asm__ volatile("fxrstor64 (%0)" : : "r"(state) : "memory");
}

void arch_user_set_stack(void *stack)
{
    cores[gdt_cpu()].kernel_stack = (uintptr_t)stack;
    gdt_set_kernel_stack((uintptr_t)stack);
}

_Noreturn void arch_user_enter(uint64_t address, uint64_t stack, uint64_t argument)
{
    // Looks like the return from an interrupt. All registers except for
    // the argument are cleared, so that the program sees nothing of the kernel.
    kernel_unlock_in_interrupt();
    __asm__ volatile(
        "pushq %0\n"
        "pushq %1\n"
        "pushq %2\n"
        "pushq %3\n"
        "pushq %4\n"
        ".irp name, eax, ebx, ecx, edx, esi, ebp, r8d, r9d, r10d, r11d, r12d, r13d, r14d, r15d\n"
        "    xorl %%\\name, %%\\name\n"
        ".endr\n"
        "iretq\n"
        :
        : "i"(USER_DATA), "r"(stack), "i"(FLAG_INTERRUPTS | FLAG_ALWAYS_SET),
          "i"(USER_CODE), "r"(address), "D"(argument));
    __builtin_unreachable();
}
