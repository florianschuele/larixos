// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Reports exceptions, which are errors that the CPU detects while it runs an
// instruction. The kernel cannot repair any of them yet, so it prints what is
// known and stops.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "gdt.h"
#include "kprintf.h"

// What exception_stubs.S leaves on the stack, lowest address first.
struct registers {
    uint64_t r15, r14, r13, r12, r11, r10, r9, r8;
    uint64_t rbp, rdi, rsi, rdx, rcx, rbx, rax;
    uint64_t number, error_code;
    uint64_t rip, cs, rflags, rsp, ss;
};

enum {
    EXCEPTIONS = 32,
    STUB_SIZE = 16,
    DOUBLE_FAULT = 8,
    PAGE_FAULT = 14,
    PRESENT_INTERRUPT_GATE = 0x8e,
};

// Bits in the error code of a page fault.
enum {
    FAULT_MAPPED = 1 << 0,
    FAULT_WRITE = 1 << 1,
    FAULT_EXECUTE = 1 << 4,
};

// One entry of the interrupt descriptor table (IDT). It tells the CPU where to
// jump. For historical reasons, the address is split into three parts.
struct idt_entry {
    uint16_t address_low;
    uint16_t segment;
    uint8_t stack;
    uint8_t type;
    uint16_t address_middle;
    uint32_t address_high;
    uint32_t reserved;
};
_Static_assert(sizeof(struct idt_entry) == 16, "wrong size of an IDT entry");

static struct idt_entry idt[EXCEPTIONS];

static const char *const names[EXCEPTIONS] = {
    [0] = "division error",
    [1] = "debug",
    [2] = "non-maskable interrupt",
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
    [18] = "machine check",
    [19] = "SIMD floating-point error",
    [20] = "virtualisation error",
    [21] = "control protection error",
    [28] = "hypervisor injection",
    [29] = "hypervisor communication",
    [30] = "security error",
};

extern const char exception_stubs[];
_Noreturn void exception_report(const struct registers *r);

void arch_exceptions_init(void)
{
    gdt_load();

    for (size_t i = 0; i < EXCEPTIONS; i++) {
        uint64_t address = (uintptr_t)exception_stubs + i * STUB_SIZE;
        idt[i] = (struct idt_entry){
            .address_low = (uint16_t)address,
            .segment = KERNEL_CODE,
            // A double fault often means that the normal stack is broken.
            .stack = i == DOUBLE_FAULT ? EMERGENCY_STACK : 0,
            .type = PRESENT_INTERRUPT_GATE,
            .address_middle = (uint16_t)(address >> 16),
            .address_high = (uint32_t)(address >> 32),
        };
    }

    const struct __attribute__((packed)) {
        uint16_t last_byte;
        const struct idt_entry *table;
    } pointer = {sizeof(idt) - 1, idt};
    __asm__ volatile("lidt %0" : : "m"(pointer));
}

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

// Called by exception_stubs.S.
_Noreturn void exception_report(const struct registers *r)
{
    // The report can crash as well, for example if rbp is damaged.
    static int crashes;
    crashes++;
    if (crashes == 2) {
        kprintf("\nAnother crash during the report: exception %lu at %016lx\n",
                r->number, r->rip);
    }
    if (crashes >= 2) {
        arch_halt();
    }

    const char *name = names[r->number];
    kprintf("\nKERNEL CRASH: %s\n", name != NULL ? name : "unknown exception");
    kprintf("Exception %lu, error code %lx\n", r->number, r->error_code);
    if (r->number == PAGE_FAULT) {
        print_page_fault(r->error_code);
    } else if (r->number == DOUBLE_FAULT) {
        kprintf("Cause: the CPU could not report an earlier error, probably because the\n"
                "stack is broken. The last page fault was at %016lx\n",
                fault_address());
    }

    kprintf("Registers:\n");
    kprintf("  rax %016lx  rbx %016lx  rcx %016lx\n", r->rax, r->rbx, r->rcx);
    kprintf("  rdx %016lx  rsi %016lx  rdi %016lx\n", r->rdx, r->rsi, r->rdi);
    kprintf("  r8  %016lx  r9  %016lx  r10 %016lx\n", r->r8, r->r9, r->r10);
    kprintf("  r11 %016lx  r12 %016lx  r13 %016lx\n", r->r11, r->r12, r->r13);
    kprintf("  r14 %016lx  r15 %016lx  rbp %016lx\n", r->r14, r->r15, r->rbp);
    kprintf("  rip %016lx  rsp %016lx  flags %lx\n", r->rip, r->rsp, r->rflags);

    print_stack_trace(r->rip, r->rbp);
    kprintf("The system is halted\n");
    arch_halt();
}
