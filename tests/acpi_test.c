// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Builds ACPI tables in normal memory and reads them, including damaged ones.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "acpi.h"
#include "boot.h"
#include "fadt.h"
#include "madt.h"

enum { MEMORY_SIZE = 4096, RSDP = 16, RSDT = 100, XSDT = 200, OTHER = 300, MADT = 401 };

static uint8_t *memory; // Physical address N is at memory + N.
static struct boot_info info;
static int failures;

static void check(int ok, const char *what)
{
    if (!ok) {
        printf("acpi test: wrong: %s\n", what);
        failures++;
    }
}

static void put(size_t at, uint64_t value, size_t size)
{
    for (size_t i = 0; i < size; i++) {
        memory[at + i] = (uint8_t)(value >> 8 * i);
    }
}

static void fix_checksum(size_t start, size_t length, size_t checksum)
{
    memory[checksum] = 0;
    uint8_t sum = 0;
    for (size_t i = 0; i < length; i++) {
        sum = (uint8_t)(sum + memory[start + i]);
    }
    memory[checksum] = (uint8_t)-sum;
}

static void table(size_t at, const char *signature, uint32_t length)
{
    memcpy(memory + at, signature, 4);
    put(at + 4, length, 4);
    fix_checksum(at, length, at + 9);
}

// The machine of the tests: two tables, listed in an RSDT and an XSDT. The
// interrupt table looks like the one of a typical PC.
static void build(uint8_t revision)
{
    static const uint8_t entries[] = {
        0, 8, 0, 0, 1, 0, 0, 0,                          // A CPU core.
        1, 12, 1, 0, 0, 0, 0xc0, 0xfe, 0, 0, 0, 0,       // I/O APIC at fec00000.
        1, 12, 2, 0, 0, 0x10, 0xc0, 0xfe, 24, 0, 0, 0,   // A second one.
        2, 10, 0, 0, 2, 0, 0, 0, 0, 0,                   // Interrupt 0 at input 2.
        2, 10, 0, 9, 9, 0, 0, 0, 0x0f, 0,                // 9: active low, level.
        2, 10, 0, 200, 9, 0, 0, 0, 0, 0,                 // No classic interrupt.
    };
    memset(memory, 0, MEMORY_SIZE);

    put(MADT + 36, 0xfee00000, 4);
    memcpy(memory + MADT + 44, entries, sizeof(entries));
    table(MADT, "APIC", 44 + sizeof(entries));
    table(OTHER, "FACP", 40);

    put(RSDT + 36, OTHER, 4);
    put(RSDT + 40, MADT, 4);
    table(RSDT, "RSDT", 44);
    put(XSDT + 36, OTHER, 8);
    put(XSDT + 44, MADT, 8);
    table(XSDT, "XSDT", 52);

    memcpy(memory + RSDP, "RSD PTR ", 8);
    memory[RSDP + 15] = revision;
    put(RSDP + 16, RSDT, 4);
    put(RSDP + 24, revision >= 2 ? XSDT : 0xffffffffffff, 8);
    fix_checksum(RSDP, 20, RSDP + 8);

    info = (struct boot_info){
        .physical_map = (uintptr_t)memory, .acpi = memory + RSDP,
    };
}

static const void *found(const char *signature)
{
    return acpi_find(&info, signature);
}

static void test_find(void)
{
    build(2);
    check(found("APIC") == memory + MADT, "64-bit list");
    check(found("FACP") == memory + OTHER, "first table");
    check(found("HPET") == NULL, "missing table");

    build(0);
    check(found("APIC") == memory + MADT, "32-bit list");

    build(2);
    memory[XSDT + 20]++;
    check(found("APIC") == memory + MADT, "damaged 64-bit list");
    memory[RSDT + 20]++;
    check(found("APIC") == NULL, "both lists damaged");

    build(2);
    memory[MADT + 40]++;
    check(found("APIC") == NULL, "damaged table");
    build(2);
    put(MADT + 4, 0xffffffff, 4);
    check(found("APIC") == NULL, "table with an impossible length");
    build(2);
    memory[RSDP + 9]++;
    check(found("APIC") == NULL, "damaged starting point");
    build(2);
    info.acpi = NULL;
    check(found("APIC") == NULL, "no ACPI at all");
}

static void test_madt(void)
{
    struct interrupt_controllers c;
    build(2);
    check(madt_read(found("APIC"), &c), "usable table");
    check(c.local_apic == 0xfee00000 && c.io_apic == 0xfec00000, "addresses");
    check(c.isa[0].input == 2 && c.isa[1].input == 1, "inputs");
    check(c.isa[9].active_low && c.isa[9].level, "flags of interrupt 9");
    check(!c.isa[1].active_low && !c.isa[1].level, "flags of interrupt 1");

    // An entry that says it has no length must not lead to an endless loop, and
    // one that is too long must not be read.
    build(2);
    memory[MADT + 44 + 1] = 0;
    table(MADT, "APIC", 44 + 60);
    check(!madt_read(found("APIC"), &c), "entry without length");

    // The table in a block of exactly its size, so that AddressSanitizer finds
    // every access behind its end.
    for (uint32_t length = 36; length < 104; length++) {
        build(2);
        table(MADT, "APIC", length);
        void *copy = malloc(length);
        if (copy == NULL) {
            abort();
        }
        memcpy(copy, memory + MADT, length);
        madt_read(copy, &c);
        free(copy);
    }

    build(2);
    put(MADT + 44, 5 | 12 << 8, 4);
    put(MADT + 48, 0x1234567000, 8);
    memory[MADT + 56] = 1;
    memory[MADT + 57] = 12;
    put(MADT + 58, 0, 2);
    put(MADT + 60, 0xfec00000, 4);
    put(MADT + 64, 0, 4);
    table(MADT, "APIC", 44 + 24);
    check(madt_read(found("APIC"), &c) && c.local_apic == 0x1234567000,
          "64-bit address of the local APIC");
}

static void test_fadt(void)
{
    enum { AT = 1000, OLD_LENGTH = 116, NEW_LENGTH = 244 };
    const struct acpi_table *fadt = (const struct acpi_table *)(memory + AT);
    uint16_t port = 0;

    memset(memory, 0, MEMORY_SIZE);
    put(AT + 76, 0x608, 4);
    memory[AT + 91] = 4;
    table(AT, "FACP", OLD_LENGTH);
    check(fadt_timer_port(fadt, &port) && port == 0x608, "timer in an old table");

    table(AT, "FACP", NEW_LENGTH);
    check(fadt_timer_port(fadt, &port) && port == 0x608, "timer without new address");

    memory[AT + 208] = 1;
    put(AT + 212, 0x1808, 8);
    check(fadt_timer_port(fadt, &port) && port == 0x1808, "new address of the timer");
    memory[AT + 208] = 0;
    check(!fadt_timer_port(fadt, &port), "timer in memory");
    memory[AT + 208] = 1;
    put(AT + 212, 0x10000, 8);
    check(!fadt_timer_port(fadt, &port), "impossible port");

    memory[AT + 91] = 0;
    check(!fadt_timer_port(fadt, &port), "no timer");

    uint16_t first = 0, second = 1;
    uint64_t dsdt = 0;
    check(!fadt_power(fadt, &first, &second, &dsdt), "no port for the power");
    put(AT + 64, 0x604, 4);
    check(!fadt_power(fadt, &first, &second, &dsdt), "no table with the values");
    put(AT + 40, 0x7000, 4);
    check(fadt_power(fadt, &first, &second, &dsdt) && first == 0x604 && second == 0 &&
              dsdt == 0x7000,
          "one port for the power");
    put(AT + 68, 0x704, 4);
    put(AT + 140, 0x123456000, 8);
    check(fadt_power(fadt, &first, &second, &dsdt) && second == 0x704 && dsdt == 0x123456000,
          "two ports and a long address");

    // The object _S5_ as QEMU writes it, and with larger values behind other code.
    static const uint8_t zeros[] = {0x08, '_', 'S', '5', '_', 0x12, 0x06, 0x04, 0, 0, 0, 0};
    static const uint8_t larger[] = {0x10, 0x08, '_', 'S', '4', '_', 0x08, '_', 'S', '5', '_',
                                     0x12, 0x08, 0x04, 0x0a, 0x05, 0x0a, 0x07, 0, 0};
    static const uint8_t cut_off[] = {0x08, '_', 'S', '5', '_', 0x12, 0x06, 0x04, 0x0a};
    uint8_t a = 9, b = 9;
    check(fadt_off_values(zeros, sizeof zeros, &a, &b) && a == 0 && b == 0, "values of 0");
    check(fadt_off_values(larger, sizeof larger, &a, &b) && a == 5 && b == 7, "larger values");
    check(!fadt_off_values(cut_off, sizeof cut_off, &a, &b), "a table that ends too early");
    check(!fadt_off_values(zeros, 5, &a, &b), "no such object");

    // Exactly the size of the table, as above.
    for (uint32_t length = 36; length < NEW_LENGTH; length++) {
        memory[AT + 91] = 4;
        table(AT, "FACP", length);
        void *copy = malloc(length);
        if (copy == NULL) {
            abort();
        }
        memcpy(copy, memory + AT, length);
        fadt_timer_port(copy, &port);
        free(copy);
    }
}

int main(void)
{
    memory = calloc(1, MEMORY_SIZE);
    if (memory == NULL) {
        abort();
    }
    test_find();
    test_madt();
    test_fadt();
    free(memory);

    if (failures == 0) {
        printf("acpi test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
