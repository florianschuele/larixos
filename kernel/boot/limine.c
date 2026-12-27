// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Hand-over from the Limine boot loader. This is the only file in the kernel
// that knows its protocol. It translates Limine's data into struct boot_info.

#include <limine.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "screen.h"
#include "syscall.h"

// Limine searches the loaded kernel for the magic numbers in these objects and
// writes its answers into them before the kernel starts. The compiler does not
// know that, hence "volatile" and "used".

// The protocol revision that the kernel expects. Limine sets the last number
// to 0 if it supports it.
__attribute__((used, aligned(8)))
static volatile uint64_t base_revision[3] = LIMINE_BASE_REVISION(6);

__attribute__((used, aligned(8)))
static volatile struct limine_memmap_request memory_map_request = {
    .id = LIMINE_MEMMAP_REQUEST_ID,
};

__attribute__((used, aligned(8)))
static volatile struct limine_framebuffer_request framebuffer_request = {
    .id = LIMINE_FRAMEBUFFER_REQUEST_ID,
};

__attribute__((used, aligned(8)))
static volatile struct limine_hhdm_request physical_map_request = {
    .id = LIMINE_HHDM_REQUEST_ID,
};

__attribute__((used, aligned(8)))
static volatile struct limine_rsdp_request acpi_request = {
    .id = LIMINE_RSDP_REQUEST_ID,
};

__attribute__((used, aligned(8)))
static volatile struct limine_executable_address_request kernel_request = {
    .id = LIMINE_EXECUTABLE_ADDRESS_REQUEST_ID,
};

__attribute__((used, aligned(8)))
static volatile struct limine_mp_request cpus_request = {
    .id = LIMINE_MP_REQUEST_ID,
};

__attribute__((used, section(".limine_requests")))
static volatile struct limine_module_request files_request = {
    .id = LIMINE_MODULE_REQUEST_ID,
};

enum { MAX_REGIONS = 256, MAX_FILES = MOST_FILES };

static struct memory_region regions[MAX_REGIONS];
static struct boot_file files[MAX_FILES];
static char file_names[MAX_FILES][LONGEST_NAME + 1];
static struct boot_info boot_info = {.memory = regions, .files = files};

_Noreturn void boot_start(void);

static _Noreturn void fail(const char *reason)
{
    arch_serial_init();
    screen_init(&boot_info.screen);
    kprintf("Larix cannot start: %s\n", reason);
    arch_halt();
}

static enum memory_type translate_type(uint64_t type)
{
    switch (type) {
    case LIMINE_MEMMAP_USABLE:
        return MEMORY_FREE;
    case LIMINE_MEMMAP_BOOTLOADER_RECLAIMABLE:
        return MEMORY_BOOT_DATA;
    case LIMINE_MEMMAP_EXECUTABLE_AND_MODULES:
        return MEMORY_KERNEL;
    case LIMINE_MEMMAP_FRAMEBUFFER:
        return MEMORY_SCREEN;
    case LIMINE_MEMMAP_ACPI_RECLAIMABLE:
        return MEMORY_ACPI_TABLES;
    case LIMINE_MEMMAP_ACPI_NVS:
    case LIMINE_MEMMAP_RESERVED_MAPPED:
        return MEMORY_FIRMWARE;
    default:
        // Reserved or broken memory, and all types added in the future.
        return MEMORY_RESERVED;
    }
}

static void translate_memory_map(void)
{
    const struct limine_memmap_response *map = memory_map_request.response;
    if (map == NULL) {
        fail("the boot loader provides no memory map");
    }
    if (map->entry_count > MAX_REGIONS) {
        fail("the memory map has too many entries");
    }

    for (size_t i = 0; i < map->entry_count; i++) {
        const struct limine_memmap_entry *entry = map->entries[i];
        regions[i] = (struct memory_region){
            .start = entry->base,
            .size = entry->length,
            .type = translate_type(entry->type),
        };
    }
    boot_info.memory_count = map->entry_count;
}

// The kernel also works without a screen, so nothing here stops it.
static void translate_screen(void)
{
    const struct limine_framebuffer_response *response = framebuffer_request.response;
    if (response == NULL || response->framebuffer_count == 0) {
        return;
    }
    const struct limine_framebuffer *fb = response->framebuffers[0];
    if (fb->memory_model != LIMINE_FRAMEBUFFER_RGB || fb->bpp != 32 ||
        fb->red_mask_size < 8 || fb->green_mask_size < 8 || fb->blue_mask_size < 8) {
        return;
    }

    boot_info.screen = (struct screen){
        .pixels = fb->address,
        .width = fb->width,
        .height = fb->height,
        .stride = fb->pitch / sizeof(uint32_t),
        // With more than 8 bits per colour, the kernel uses the upper 8.
        .red_shift = fb->red_mask_shift + fb->red_mask_size - 8U,
        .green_shift = fb->green_mask_shift + fb->green_mask_size - 8U,
        .blue_shift = fb->blue_mask_shift + fb->blue_mask_size - 8U,
    };
}

static void translate_addresses(void)
{
    if (physical_map_request.response == NULL || kernel_request.response == NULL) {
        fail("the boot loader does not say where the memory is mapped");
    }
    boot_info.physical_map = physical_map_request.response->offset;
    boot_info.kernel = kernel_request.response->physical_base;
    if (acpi_request.response != NULL) {
        boot_info.acpi = acpi_request.response->address;
    }
}

// The path is in memory that the kernel uses for other things later, so the name of
// the file is copied.
static void copy_name(char *name, const char *path)
{
    size_t length = 0;
    for (const char *p = path; *p != '\0'; p++) {
        if (*p == '/') {
            length = 0;
        } else if (length < LONGEST_NAME) {
            name[length++] = *p;
        }
    }
    name[length] = '\0';
}

static void translate_files(void)
{
    const struct limine_module_response *response = files_request.response;
    if (response == NULL) {
        return;
    }
    if (response->module_count > MAX_FILES) {
        fail("too many programs");
    }
    for (size_t i = 0; i < response->module_count; i++) {
        const struct limine_file *file = response->modules[i];
        copy_name(file_names[i], file->path);
        files[i] = (struct boot_file){
            .name = file_names[i], .data = file->address, .size = file->size,
        };
    }
    boot_info.file_count = response->module_count;
}

static void (*cpu_entry)(uint64_t number);

// Where another core continues when it leaves the boot loader.
static void cpu_arrives(struct limine_mp_info *info)
{
    cpu_entry(info->extra_argument);
    arch_halt();
}

// The boot loader keeps the other cores in a loop, in which each one looks at an
// address of its own. As soon as there is one, the core jumps to it.
static void start_cpus(void (*entry)(uint64_t number))
{
    const struct limine_mp_response *response = cpus_request.response;
    cpu_entry = entry;
    uint64_t number = 1;
    for (uint64_t i = 0; i < response->cpu_count; i++) {
        struct limine_mp_info *cpu = response->cpus[i];
        if (cpu->lapic_id != response->bsp_lapic_id) {
            cpu->extra_argument = number++;
            __atomic_store_n(&cpu->goto_address, cpu_arrives, __ATOMIC_SEQ_CST);
        }
    }
}

static void translate_cpus(void)
{
    boot_info.cpu_count = 1;
    if (cpus_request.response != NULL && cpus_request.response->cpu_count > 1) {
        boot_info.cpu_count = cpus_request.response->cpu_count;
        boot_info.start_cpus = start_cpus;
    }
}

// Entry point of the kernel, named in the linker script. Limine jumps here with
// a valid stack and interrupts disabled. There is no caller to return to.
_Noreturn void boot_start(void)
{
    if (!LIMINE_BASE_REVISION_SUPPORTED(base_revision)) {
        fail("the boot loader is too old");
    }
    translate_screen();
    translate_memory_map();
    translate_addresses();
    translate_files();
    translate_cpus();
    arch_start(&boot_info);
}
