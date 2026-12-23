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
#include "gdt.h"
#include "keyboard.h"
#include "kprintf.h"
#include "panic.h"
#include "timer.h"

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
void interrupt_handle(const struct registers *r);

void arch_exceptions_init(void)
{
    gdt_load();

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

    const struct __attribute__((packed)) {
        uint16_t last_byte;
        const struct idt_entry *table;
    } pointer = {sizeof(idt) - 1, idt};
    __asm__ volatile("lidt %0" : : "m"(pointer));
}

// Called by interrupt_stubs.S.
void interrupt_handle(const struct registers *r)
{
    if (r->number < EXCEPTIONS) {
        exception_report(r);
    }

    switch (r->number) {
    case TIMER_VECTOR:
        timer_interrupt();
        break;
    case KEYBOARD_VECTOR:
        keyboard_interrupt();
        break;
    case SPURIOUS_VECTOR:
        // The reason disappeared before the CPU could ask for it. The local APIC
        // does not wait for an answer in this case.
        return;
    default:
        kprintf("\nInterrupt %lu\n", r->number);
        panic("nothing handles this interrupt");
    }
    apic_end_interrupt();
}

void arch_wait_for_interrupt(void)
{
    // sti takes effect only after the next instruction, so no interrupt can slip
    // in before hlt and leave the CPU asleep. "memory" tells the compiler that
    // the interrupt may have changed any variable.
    __asm__ volatile("sti; hlt; cli" : : : "memory");
}
