// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Tells the CPU where to jump when an exception or interrupt occurs, and passes
// it on to the right function.

#include "interrupt.h"

#include <stddef.h>
#include <stdint.h>

#include "apic.h"
#include "arch.h"
#include "device.h"
#include "gdt.h"
#include "kprintf.h"
#include "lock.h"
#include "panic.h"
#include "process.h"
#include "syscall.h"
#include "syscall_run.h"
#include "thread.h"
#include "timer.h"
#include "user.h"

enum {
    STUB_SIZE = 16,
    DOUBLE_FAULT = 8,
    PRESENT_INTERRUPT_GATE = 0x8e,
};

// One entry of the interrupt descriptor table (IDT). For historical reasons, the
// address to jump to is split into three parts.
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

static struct idt_entry idt[VECTORS];

extern const char interrupt_stubs[];
void interrupt_handle(struct registers *r);

static void load_table(void)
{
    const struct __attribute__((packed)) {
        uint16_t last_byte;
        const struct idt_entry *table;
    } pointer = {sizeof(idt) - 1, idt};
    __asm__ volatile("lidt %0" : : "m"(pointer));
}

void arch_exceptions_init(void)
{
    gdt_load(0);
    for (size_t i = 0; i < VECTORS; i++) {
        uint64_t address = (uintptr_t)interrupt_stubs + i * STUB_SIZE;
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
    load_table();
    user_init();
}

// All cores share the table that the first one has filled.
void interrupt_init_cpu(size_t cpu)
{
    gdt_load(cpu);
    load_table();
    user_init();
}

// Called by interrupt_stubs.S.
void interrupt_handle(struct registers *r)
{
    // The lowest bits of the code segment are 0 if the kernel itself was interrupted.
    enum { PRIVILEGE_MASK = 3 };
    if (r->number == SYSCALL_VECTOR) {
        kernel_lock_in_interrupt();
        const uint64_t arguments[] = {r->rdi, r->rsi, r->rdx, r->r10};
        r->rax = (uint64_t)syscall_run(r->rax, arguments);
        process_before_running();
        kernel_unlock_in_interrupt();
        return;
    }
    if (r->number < EXCEPTIONS) {
        // A program never holds the lock. The kernel itself may hold it, but then the
        // report is the last thing it does.
        if ((r->cs & PRIVILEGE_MASK) != 0) {
            kernel_lock_in_interrupt();
        }
        exception_report(r);
        process_exit(PROCESS_CRASHED);
    }

    // The reason disappeared before the CPU could ask for it. The local APIC does
    // not wait for an answer in this case.
    if (r->number == SPURIOUS_VECTOR) {
        return;
    }
    // Another core holds the kernel lock and waits for this, so it must not need
    // the lock.
    if (r->number == FORGET_VECTOR) {
        arch_cpu_answer();
        apic_end_interrupt();
        return;
    }
    if (r->number == HALT_VECTOR) {
        arch_halt();
    }
    if (r->number == TIMER_VECTOR && !thread_needs_timer()) {
        apic_end_interrupt();
        return;
    }

    kernel_lock_in_interrupt();
    switch (r->number) {
    case TIMER_VECTOR:
        timer_interrupt();
        break;
    case WAKE_VECTOR:
        // Leaving the kernel looks for a more urgent thread and for a thread that
        // has to end, which is all that the other core wants.
        break;
    default:
        if (r->number < DEVICE_VECTOR || r->number >= DEVICE_VECTOR + ARCH_INTERRUPT_LINES) {
            kprintf("\nInterrupt %lu\n", r->number);
            panic("nothing handles this interrupt");
        }
        // A program handles it, some time later. Until then, the line must be quiet.
        arch_interrupt_block((uint32_t)r->number - DEVICE_VECTOR);
        device_interrupt((uint32_t)r->number - DEVICE_VECTOR);
        break;
    }
    apic_end_interrupt();

    // The time of the interrupted thread is over. It continues here when it is its
    // turn again, and then returns to the code that was interrupted.
    if (r->number == TIMER_VECTOR) {
        thread_timer();
    }
    // The kernel itself is interrupted only where it pauses in the middle of long
    // work. A thread that has to end must finish that work first, so it ends when it
    // returns to its program, and not here.
    if ((r->cs & PRIVILEGE_MASK) != 0) {
        process_before_running();
    }
    kernel_unlock_in_interrupt();
}

// "memory" tells the compiler that other code may change any variable while
// interrupts are allowed.
void arch_allow_interrupts(void)
{
    __asm__ volatile("sti" : : : "memory");
}

void arch_block_interrupts(void)
{
    __asm__ volatile("cli" : : : "memory");
}

void arch_wait_for_interrupt(void)
{
    // sti takes effect only after the next instruction, so no interrupt can slip
    // in before hlt and leave the CPU asleep.
    __asm__ volatile("sti; hlt; cli" : : : "memory");
}
