// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The functions that every CPU-specific part of the kernel provides. Common
// kernel code reaches the CPU only through this file.

#ifndef LARIX_ARCH_H
#define LARIX_ARCH_H

#include <stdbool.h>
#include <stdint.h>

#include "boot.h"
#include "process.h"

// Switches to the stack of the kernel and calls kernel_main().
_Noreturn void arch_start(const struct boot_info *info);

// The addresses that programs can use. The first ones stay free, so that a wrong
// pointer close to 0 is noticed.
#define ARCH_USER_START 0x10000ULL
#define ARCH_USER_END 0x00007ffffffff000ULL

// How the ELF format names this CPU.
enum { ARCH_ELF_CPU = 62 };

// The floating-point registers. The kernel itself never uses them, so they are
// saved only when another program runs. A new state is all zeros at first.
enum { ARCH_FLOAT_STATE_SIZE = 512 };
void arch_float_prepare(void *state);
void arch_float_save(void *state);
void arch_float_load(const void *state);

// The address space of a process is identified by a number other than 0.
// Creating one returns 0 if there is not enough memory. Destroying one frees its page
// tables, but not the memory that is mapped.
uint64_t arch_space_create(void);
void arch_space_destroy(uint64_t space);

// Switches to an address space. 0 stands for the one of the kernel.
void arch_space_use(uint64_t space);

// Adds a page. Returns false if there is already one at this address, or not enough
// memory for the page tables. Registers of a device are mapped so that every access
// reaches the device at once.
bool arch_space_map(uint64_t space, uint64_t address, uint64_t physical,
                    enum memory_rights rights, bool device);

// Removes a page if there is one.
void arch_space_unmap(uint64_t space, uint64_t address);

// Returns the physical address of memory that a program can access in this way, or 0.
// Registers of devices do not count: the kernel never reads or writes them for a
// program.
enum access { ACCESS_ANY, ACCESS_WRITE };
uint64_t arch_space_find(uint64_t space, uint64_t address, enum access access);

// Continues as a program, at this address and with this stack. The program finds the
// argument in its first register for arguments. Releases the kernel lock.
_Noreturn void arch_user_enter(uint64_t address, uint64_t stack, uint64_t argument);

// Sets the stack for everything that leads from the program back into the kernel.
void arch_user_set_stack(void *stack);

// Creates a stack for a thread and returns its upper end, or NULL if there is not
// enough memory.
void *arch_stack_create(void);
void arch_stack_free(void *stack);

// Prepares a new stack so that switching to it calls a function, which must never
// return. Returns the position to switch to.
void *arch_stack_prepare(void *stack, void (*start)(void));

// Stores the position in the current stack and continues at another one. Returns
// when something switches back.
void arch_stack_switch(void **old, void *new);

// Stops this CPU for good.
_Noreturn void arch_halt(void);

// From here on, errors that the CPU detects lead to a crash report. Before, they
// restart the machine.
void arch_exceptions_init(void);

// Replaces the page tables of the boot loader. From here on, only memory that the
// kernel needs is mapped, each part with as few access rights as possible. Needs
// pages_init().
void arch_paging_init(const struct boot_info *info);

// Finds the interrupt controllers and starts the timer. Needs
// arch_paging_init().
void arch_interrupts_init(const struct boot_info *info);

// The largest number of CPU cores that run threads. Further ones stay halted.
enum { ARCH_MOST_CPUS = 8 };

// The number of the core that runs this code, from 0. Core 0 has started the kernel.
size_t arch_cpu(void);

// How many cores run threads, or will do so after arch_cpus_start().
size_t arch_cpu_count(void);

// Takes the other cores over from the boot loader. They wait until
// arch_cpus_start(). Needs arch_paging_init(), and has to happen before the memory
// of the boot loader is used for other things.
void arch_cpus_take_over(const struct boot_info *info);

// Lets the other cores run threads. Needs arch_interrupts_init(). Each one joins
// as soon as it gets the kernel lock.
void arch_cpus_start(void);

// Interrupts another core, so that it looks for a more urgent thread, or notices
// that its thread has to end.
void arch_cpu_wake(size_t cpu);

// Makes all other cores forget what they remember about the addresses of
// programs, and waits until they have. Needed when memory is taken away from a
// program that can be running on another core.
void arch_cpus_forget_addresses(void);

// A core that waits for the kernel lock calls this again and again. It answers
// what another core, which holds the lock, waits for.
void arch_cpu_answer(void);

// Stops all other cores for good, before a report about a crash.
void arch_cpus_halt(void);

// Finds out how the machine is switched off, and does that. Without the first one,
// or on a machine that does not say how, the second one only halts the CPU.
void arch_power_init(const struct boot_info *info);
_Noreturn void arch_power_off(void);

// Only for the kernel lock, see lock.h. Waiting allows interrupts for as long as
// the CPU sleeps, and returns after one has been handled.
void arch_allow_interrupts(void);
void arch_block_interrupts(void);
void arch_wait_for_interrupt(void);

// Devices that programs drive. A value at a port has 1, 2 or 4 bytes. The first
// interrupt lines are wires to devices. A device on one of the others interrupts by
// sending a message, which its driver has to tell it.
enum { ARCH_PORTS = 65536, ARCH_WIRED_LINES = 16, ARCH_INTERRUPT_LINES = 32 };

// No device has registers behind this physical address.
#define ARCH_LAST_PHYSICAL 0x000fffffffffffffULL
uint32_t arch_port_read(uint16_t port, unsigned size);
void arch_port_write(uint16_t port, unsigned size, uint32_t value);

// From now on, interrupts on this line lead to device_interrupt(), and block the
// line until it is allowed again. It starts blocked.
void arch_interrupt_connect(uint32_t line);
void arch_interrupt_allow(uint32_t line);
void arch_interrupt_block(uint32_t line);

// What a device has to send to interrupt on this line: a value in the lowest 16 bits
// of the result, and the address to send it to in the bits above. Returns 0 for a
// line that is a wire.
uint64_t arch_interrupt_message(uint32_t line);

// Time since the timer started, in nanoseconds. Needs the kernel lock.
uint64_t arch_uptime_ns(void);

// A counter in the CPU for measuring short times. Reading it is much faster than
// asking for the time. The conversion works only after arch_interrupts_init().
uint64_t arch_cycles(void);
uint64_t arch_cycles_to_ns(uint64_t cycles);

// Serial port for early messages and crash reports.
void arch_serial_init(void);
void arch_serial_put(char c);

#endif
