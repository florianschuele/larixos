// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that starts small programs, most of which do something forbidden. The
// build links it in place of kernel/main.c.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "object.h"
#include "pages.h"
#include "panic.h"
#include "process.h"
#include "syscall.h"
#include "thread.h"

#define TEXT_(x) #x
#define TEXT(x) TEXT_(x)

// Assembly code needs the numbers themselves.
#define NUMBER_EXIT 0
#define NUMBER_PRINT 1
#define NUMBER_SLEEP 2
#define NUMBER_UNKNOWN_CALL -1
#define NUMBER_BAD_ADDRESS -2
#define NUMBER_BAD_ARGUMENT -3
_Static_assert(NUMBER_EXIT == SYSCALL_EXIT && NUMBER_PRINT == SYSCALL_PRINT &&
                   NUMBER_SLEEP == SYSCALL_SLEEP,
               "wrong number of a system call");
_Static_assert(NUMBER_UNKNOWN_CALL == ERROR_UNKNOWN_CALL &&
                   NUMBER_BAD_ADDRESS == ERROR_BAD_ADDRESS &&
                   NUMBER_BAD_ARGUMENT == ERROR_BAD_ARGUMENT,
               "wrong number of an error");

// Each program fits into one page. It starts with its data page in rsp - 4096.
#define PROGRAM(name, code) \
    __asm__(".pushsection .rodata\n.balign 16\n" #name ":\n" code \
            "\n" #name "_end:\n.popsection\n"); \
    extern const char name[]; \
    extern const char name##_end[]

#define CALL(number) "movl $" TEXT(number) ", %eax\n syscall\n"
#define PRINT(text) \
    "leaq 7f(%rip), %rdi\n movl $(8f - 7f), %esi\n" CALL(NUMBER_PRINT) \
    "jmp 9f\n 7: .ascii \"" text "\"\n 8:\n 9:\n"
#define EXIT CALL(NUMBER_EXIT)

// Counts in its own memory and in registers, with pauses in between.
PROGRAM(counter,
        "leaq -4096(%rsp), %rbx\n"
        "movl $0x0a30, (%rbx)\n" // "0" and a new line.
        "movabsq $0x123456789abcdef0, %r15\n"
        "1: incl (%rbx)\n"
        PRINT("Counter: ")
        "movq %rbx, %rdi\n movl $2, %esi\n" CALL(NUMBER_PRINT)
        "movl $20000000, %edi\n" CALL(NUMBER_SLEEP) // 20 milliseconds.
        "movabsq $0x123456789abcdef0, %rax\n"
        "cmpq %rax, %r15\n jne 2f\n"
        "cmpb $'5', (%rbx)\n jb 1b\n"
        PRINT("Counter finished\\n") EXIT
        "2:" PRINT("Counter: a register changed\\n") EXIT);

// Never gives up the CPU and has no usable stack.
PROGRAM(greedy, "xorl %esp, %esp\n 1: jmp 1b\n");

PROGRAM(read_kernel, "movq $0xffffffff80000000, %rax\n movq (%rax), %rbx\n"
        PRINT("NOT STOPPED\\n") EXIT);
PROGRAM(write_code, "leaq write_code(%rip), %rax\n movl $0, (%rax)\n"
        PRINT("NOT STOPPED\\n") EXIT);
PROGRAM(run_data, "leaq -4096(%rsp), %rax\n movb $0xc3, (%rax)\n call *%rax\n"
        PRINT("NOT STOPPED\\n") EXIT);
PROGRAM(null_pointer, "xorl %eax, %eax\n movl (%rax), %ebx\n"
        PRINT("NOT STOPPED\\n") EXIT);
PROGRAM(block_interrupts, "cli\n" PRINT("NOT STOPPED\\n") EXIT);
PROGRAM(use_port, "movl $0x3f8, %edx\n movb $'X', %al\n outb %al, %dx\n"
        PRINT("NOT STOPPED\\n") EXIT);

// Must not come back at once because of an overflow.
PROGRAM(sleep_forever, "movq $-1, %rdi\n" CALL(NUMBER_SLEEP) PRINT("WOKE UP\n") EXIT);

// Passes wrong addresses to the kernel. Each call must return an error.
#define EXPECT(error) "cmpq $" TEXT(error) ", %rax\n jne 2f\n"
PROGRAM(wrong_arguments,
        "movq $0xffffffff80000000, %rdi\n movl $8, %esi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ADDRESS)
        "movq $0xffff800000100000, %rdi\n movl $8, %esi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ADDRESS)
        "xorl %edi, %edi\n movl $8, %esi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ADDRESS)
        // Starts in memory of the program and ends behind it.
        "leaq -4(%rsp), %rdi\n movl $8, %esi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ADDRESS)
        "movabsq $0x8000000000000000, %rdi\n movl $8, %esi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ADDRESS)
        "movq %rsp, %rdi\n movq $-1, %rsi\n"
        CALL(NUMBER_PRINT) EXPECT(NUMBER_BAD_ARGUMENT)
        "movl $12345, %eax\n syscall\n" EXPECT(NUMBER_UNKNOWN_CALL)
        PRINT("All wrong arguments refused\\n") EXIT
        "2:" PRINT("WRONG RESULT\\n") EXIT);

enum { CODE = 0x400000, DATA = 0x800000 };

static void start(const char *name, size_t name_length, const char *code, const char *end)
{
    struct process *process = process_create(name, name_length);
    if (process == NULL ||
        !process_add_memory(process, CODE, PAGE_SIZE, MEMORY_EXECUTE) ||
        !process_add_memory(process, DATA, PAGE_SIZE, MEMORY_WRITE) ||
        !process_fill(process, CODE, code, (size_t)(end - code)) ||
        process_start(process, CODE, DATA + PAGE_SIZE, 0) != 0) {
        panic("a program could not be started");
    }
    object_release((struct object *)process);
}

#define START(name) start(#name, sizeof(#name) - 1, name, name##_end)

static void start_all(void)
{
    START(counter);
    START(read_kernel);
    START(write_code);
    START(run_data);
    START(null_pointer);
    START(block_interrupts);
    START(use_port);
    START(wrong_arguments);
    thread_sleep(SECOND);
}

static void check_mapping_limits(void)
{
    struct process *p = process_create("limits", 6);
    int accepted = 0;
    if (p == NULL) {
        panic("a process could not be created");
    }
    accepted += process_add_memory(p, 0, PAGE_SIZE, MEMORY_READ);
    accepted += process_add_memory(p, CODE + 1, PAGE_SIZE, MEMORY_READ);
    accepted += process_add_memory(p, CODE, PAGE_SIZE + 1, MEMORY_READ);
    accepted += process_add_memory(p, ARCH_USER_END, PAGE_SIZE, MEMORY_READ);
    accepted += process_add_memory(p, 0xffffffff80000000, PAGE_SIZE, MEMORY_WRITE);
    accepted += process_add_memory(p, CODE, 0ULL - PAGE_SIZE, MEMORY_READ);
    process_add_memory(p, CODE, PAGE_SIZE, MEMORY_READ);
    accepted += process_add_memory(p, CODE, PAGE_SIZE, MEMORY_WRITE);
    accepted += process_add_memory(p, DATA, 1ULL << 40, MEMORY_READ);
    kprintf("%d wrong mappings accepted\n", accepted);
    object_release((struct object *)p);
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    threads_init();
    arch_interrupts_init(info);

    START(greedy);
    START(sleep_forever);
    // The first round leaves stacks behind that are used again in the second one.
    start_all();
    size_t before = pages_available();
    start_all();
    check_mapping_limits();
    kprintf("%zu pages lost\n", before - pages_available());
    kprintf("The system is halted\n");
    arch_halt();
}
