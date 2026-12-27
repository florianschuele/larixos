// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The interrupt controllers of a PC. Each CPU core has a local APIC, which
// delivers interrupts to it and contains a timer. The I/O APIC collects the
// interrupts of the devices and passes them on to a local APIC.

#include "apic.h"

#include <stddef.h>
#include <stdint.h>

#include "acpi.h"
#include "arch.h"
#include "boot.h"
#include "interrupt.h"
#include "kprintf.h"
#include "madt.h"
#include "msr.h"
#include "paging.h"
#include "panic.h"
#include "timer.h"

enum {
    // Registers of the local APIC, as offsets in bytes.
    LOCAL_ID = 0x20,
    LOCAL_VERSION = 0x30,
    LOCAL_END_INTERRUPT = 0xb0,
    LOCAL_SPURIOUS = 0xf0, // Also turns the local APIC on.
    LOCAL_SEND = 0x300,    // Sends an interrupt to other cores, when it is written.
    LOCAL_SEND_TO = 0x310, // The receiver, to be written first.
    LOCAL_TIMER = 0x320,
    LOCAL_TIMER_START = 0x380,
    LOCAL_TIMER_COUNT = 0x390,
    LOCAL_TIMER_DIVIDER = 0x3e0,

    // The I/O APIC has two registers in memory. The first selects one of many
    // internal registers, the second gives access to it.
    IO_SELECT = 0x00,
    IO_DATA = 0x10,
    IO_VERSION = 1,
    IO_INPUTS = 0x10, // Two registers for each input.
};

enum {
    APIC_BASE_MSR = 0x1b,
    X2APIC_MODE = 1 << 10,
};

// Values for the registers of the local APIC.
enum {
    LOCAL_ON = 1 << 8,
    SEND_PENDING = 1 << 12,
    SEND_TO_OTHERS = 3 << 18,
    TIMER_BLOCKED = 1 << 16,
    TIMER_REPEAT = 1 << 17,
    DIVIDE_BY_1 = 0xb,
};

// Bits in the first register of an input of the I/O APIC.
enum {
    INPUT_ACTIVE_LOW = 1 << 13,
    INPUT_LEVEL = 1 << 15,
    INPUT_BLOCKED = 1 << 16,
};

static struct interrupt_controllers controllers;

// What the first register of each input contains while its line is allowed.
static uint32_t line_settings[ISA_IRQS];
_Static_assert(ISA_IRQS == ARCH_WIRED_LINES, "the number of lines differs");
static volatile uint32_t *local_apic;
static volatile uint32_t *io_apic;

static uint32_t local_read(size_t offset)
{
    return local_apic[offset / sizeof(uint32_t)];
}

static void local_write(size_t offset, uint32_t value)
{
    local_apic[offset / sizeof(uint32_t)] = value;
}

static uint32_t io_read(uint32_t number)
{
    io_apic[IO_SELECT / sizeof(uint32_t)] = number;
    return io_apic[IO_DATA / sizeof(uint32_t)];
}

static void io_write(uint32_t number, uint32_t value)
{
    io_apic[IO_SELECT / sizeof(uint32_t)] = number;
    io_apic[IO_DATA / sizeof(uint32_t)] = value;
}

void apic_init(const struct boot_info *info)
{
    const struct acpi_table *madt = acpi_find(info, "APIC");
    if (madt == NULL || !madt_read(madt, &controllers)) {
        panic("the firmware describes no interrupt controller");
    }
    // In this mode, the registers are not in memory.
    if ((read_msr(APIC_BASE_MSR) & X2APIC_MODE) != 0) {
        panic("the local APIC is in x2APIC mode, which is not supported yet");
    }

    local_apic = map_device(controllers.local_apic);
    io_apic = map_device(controllers.io_apic);

    kprintf("Local APIC: %lx, version %x\n", controllers.local_apic,
            local_read(LOCAL_VERSION) & 0xff);
    kprintf("I/O APIC: %lx, %u inputs\n", controllers.io_apic,
            (io_read(IO_VERSION) >> 16 & 0xff) + 1);

    // The boot loader has blocked all other interrupts, including those of the
    // older controller, the PIC.
    local_write(LOCAL_SPURIOUS, LOCAL_ON | SPURIOUS_VECTOR);
}

void apic_init_cpu(void)
{
    local_write(LOCAL_SPURIOUS, LOCAL_ON | SPURIOUS_VECTOR);
}

uint32_t apic_id(void)
{
    return local_read(LOCAL_ID) >> 24;
}

static void send(uint32_t to, uint32_t what)
{
    if (local_apic == NULL) {
        return;
    }
    while ((local_read(LOCAL_SEND) & SEND_PENDING) != 0) {
        __asm__ volatile("pause");
    }
    local_write(LOCAL_SEND_TO, to << 24);
    local_write(LOCAL_SEND, what);
}

void apic_interrupt(uint32_t id, uint32_t vector)
{
    send(id, vector);
}

void apic_interrupt_others(uint32_t vector)
{
    send(0, vector | SEND_TO_OTHERS);
}

void arch_interrupts_init(const struct boot_info *info)
{
    apic_init(info);
    timer_init(info);
}

// The number of the first register of the input that a line uses.
static uint32_t input_of(uint32_t irq)
{
    return IO_INPUTS + 2 * controllers.isa[irq].input;
}

// A line without a wire needs no settings here. Its device sends the number of the
// interrupt directly to the local APIC.
void arch_interrupt_connect(uint32_t irq)
{
    if (irq >= ARCH_WIRED_LINES) {
        return;
    }
    uint32_t settings = DEVICE_VECTOR + irq;
    if (controllers.isa[irq].active_low) {
        settings |= INPUT_ACTIVE_LOW;
    }
    if (controllers.isa[irq].level) {
        settings |= INPUT_LEVEL;
    }
    line_settings[irq] = settings;
    // The receiver first, because the other register also turns the input on.
    // Both APICs store the number of a CPU core in the upper 8 bits.
    io_write(input_of(irq) + 1, local_read(LOCAL_ID) & 0xff000000);
    io_write(input_of(irq), settings | INPUT_BLOCKED);
}

void arch_interrupt_allow(uint32_t line)
{
    if (line < ARCH_WIRED_LINES) {
        io_write(input_of(line), line_settings[line]);
    }
}

// Only a wire can be blocked here. A device that sends messages can only be made
// quiet by its driver.
void arch_interrupt_block(uint32_t line)
{
    if (line < ARCH_WIRED_LINES) {
        io_write(input_of(line), line_settings[line] | INPUT_BLOCKED);
    }
}

uint64_t arch_interrupt_message(uint32_t line)
{
    const uint64_t message_address = 0xfee00000;
    if (line < ARCH_WIRED_LINES) {
        return 0;
    }
    // The address names the CPU core that gets the interrupt.
    uint64_t core = local_read(LOCAL_ID) >> 24;
    return (message_address | core << 12) << 16 | (DEVICE_VECTOR + line);
}

void apic_end_interrupt(void)
{
    local_write(LOCAL_END_INTERRUPT, 0);
}

void apic_timer_measure(void)
{
    local_write(LOCAL_TIMER_DIVIDER, DIVIDE_BY_1);
    local_write(LOCAL_TIMER, TIMER_BLOCKED | TIMER_VECTOR);
    local_write(LOCAL_TIMER_START, UINT32_MAX);
}

uint32_t apic_timer_passed(void)
{
    return UINT32_MAX - local_read(LOCAL_TIMER_COUNT);
}

void apic_timer_repeat(uint32_t count)
{
    local_write(LOCAL_TIMER, TIMER_REPEAT | TIMER_VECTOR);
    local_write(LOCAL_TIMER_START, count);
}
