// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Reports exceptions, which are errors that the CPU detects while it runs an
// instruction. The kernel cannot repair any of them yet, so it prints what is
// known and stops.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "interrupt.h"
#include "kprintf.h"
#include "screen.h"
#include "stack.h"
#include "thread.h"

enum {
    NON_MASKABLE_INTERRUPT = 2,
    DOUBLE_FAULT = 8,
    MACHINE_CHECK = 18,
    PAGE_FAULT = 14,
};

// Bits in the error code of a page fault.
enum {
    FAULT_MAPPED = 1 << 0,
    FAULT_WRITE = 1 << 1,
    FAULT_EXECUTE = 1 << 4,
};

static const char *const names[EXCEPTIONS] = {
    [0] = "division error",
    [1] = "debug",
    [NON_MASKABLE_INTERRUPT] = "non-maskable interrupt",
    [3] = "breakpoint",
    [4] = "overflow",
    [5] = "bound range exceeded",
    [6] = "invalid instruction",
    [7] = "floating-point unit not available",
    [DOUBLE_FAULT] = "double fault",
    [10] = "invalid task state segment",
    [11] = "segment not present",
    [12] = "stack segment fault",
    [13] = "general protection fault",
    [PAGE_FAULT] = "page fault",
    [16] = "floating-point error",
    [17] = "alignment check",
    [MACHINE_CHECK] = "machine check",
    [19] = "SIMD floating-point error",
    [20] = "virtualisation error",
    [21] = "control protection error",
    [28] = "hypervisor injection",
    [29] = "hypervisor communication",
    [30] = "security error",
};

// The address whose access caused the last page fault.
static uint64_t fault_address(void)
{
    uint64_t address;
    __asm__ volatile("movq %%cr2, %0" : "=r"(address));
    return address;
}

static void print_page_fault(uint64_t error_code)
{
    const char *action = "reading from";
    if ((error_code & FAULT_EXECUTE) != 0) {
        action = "running code at";
    } else if ((error_code & FAULT_WRITE) != 0) {
        action = "writing to";
    }
    const char *reason = "no memory is mapped there";
    if ((error_code & FAULT_MAPPED) != 0) {
        reason = "the access rights forbid it";
    }
    kprintf("Cause: %s %016lx, but %s\n", action, fault_address(), reason);
}

// Every function stores the frame pointer (rbp) of its caller and, right above
// it, the address to return to. The entry point of the kernel starts with 0.
static void print_stack_trace(uint64_t rip, uint64_t rbp)
{
    enum { MAX_DEPTH = 16 };

    kprintf("Stack trace:\n  at   %016lx\n", rip);
    for (int i = 0; i < MAX_DEPTH && rbp != 0; i++) {
        const uint64_t *frame = (const uint64_t *)rbp;
        if (frame[1] == 0) {
            break;
        }
        kprintf("  from %016lx\n", frame[1]);
        rbp = frame[0];
    }
}

// Whether a program caused the exception. Some exceptions have other causes, no
// matter what was running at the moment.
static bool caused_by_program(const struct registers *r)
{
    enum { PRIVILEGE_MASK = 3 };
    return (r->cs & PRIVILEGE_MASK) != 0 && r->number != NON_MASKABLE_INTERRUPT &&
           r->number != DOUBLE_FAULT && r->number != MACHINE_CHECK;
}

void exception_report(const struct registers *r)
{
    bool program = caused_by_program(r);

    // The report can crash as well, for example if rbp is damaged.
    static int crashes;
    if (!program) {
        crashes++;
    }
    if (crashes == 2) {
        kprintf("\nAnother crash during the report: exception %lu at %016lx\n",
                r->number, r->rip);
    }
    if (crashes >= 2) {
        arch_halt();
    }

    // After a crash of the kernel, nothing goes on. The other cores stop first, so
    // that they do not write into the report.
    if (!program) {
        arch_cpus_halt();
        screen_take_back();
    }
    const char *name = names[r->number];
    kprintf("\n%s CRASH: %s\n", program ? "PROGRAM" : "KERNEL",
            name != NULL ? name : "unknown exception");
    kprintf("Exception %lu, error code %lx\n", r->number, r->error_code);
    if (r->number == PAGE_FAULT) {
        print_page_fault(r->error_code);
    } else if (r->number == DOUBLE_FAULT && stack_guard_contains(fault_address())) {
        kprintf("Cause: the kernel stack is full\n");
    } else if (r->number == DOUBLE_FAULT) {
        kprintf("Cause: the CPU could not report an earlier error, probably because the\n"
                "stack is broken. The last page fault was at %016lx\n",
                fault_address());
    }

    kprintf("%s: %s\n", program ? "Program" : "Thread", thread_name());
    kprintf("Registers:\n");
    kprintf("  rax %016lx  rbx %016lx  rcx %016lx\n", r->rax, r->rbx, r->rcx);
    kprintf("  rdx %016lx  rsi %016lx  rdi %016lx\n", r->rdx, r->rsi, r->rdi);
    kprintf("  r8  %016lx  r9  %016lx  r10 %016lx\n", r->r8, r->r9, r->r10);
    kprintf("  r11 %016lx  r12 %016lx  r13 %016lx\n", r->r11, r->r12, r->r13);
    kprintf("  r14 %016lx  r15 %016lx  rbp %016lx\n", r->r14, r->r15, r->rbp);
    kprintf("  rip %016lx  rsp %016lx  flags %lx\n", r->rip, r->rsp, r->rflags);

    // The stack of a program can contain anything, so the kernel does not follow it.
    if (program) {
        return;
    }
    print_stack_trace(r->rip, r->rbp);
    kprintf("The system is halted\n");
    arch_halt();
}
