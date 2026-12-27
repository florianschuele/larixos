// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Entry points for exceptions and interrupts. When one occurs, the CPU pushes
// ss, rsp, rflags, cs and rip onto the stack and jumps to one of the stubs
// below. They save the other registers and call interrupt_handle() with a
// pointer to all of them. Afterwards, everything is restored and the interrupted
// code continues. The order must match struct registers.

#define VECTORS 80        // As in interrupt.h.
#define SYSCALL_VECTOR 80
#define USER_DATA 0x2b    // As in gdt.h.
#define USER_CODE 0x33

.section .text

// Stub number N starts at interrupt_stubs + 16 * N.
.balign 16
.global interrupt_stubs
interrupt_stubs:
.set number, 0
.rept VECTORS
    .balign 16
    // Only these exceptions also push an error code. For the others, a 0 takes
    // its place, so that the stack always looks the same.
    .if !(number == 8 || (number >= 10 && number <= 14) || number == 17 || number == 21 || number == 29 || number == 30)
        pushq $0
    .endif
    pushq $number
    jmp save_registers
    .set number, number + 1
.endr

// Entry point for system calls. The CPU has only stored the address to return to
// in rcx and the flags in r11, and is still on the stack of the program. After
// switching stacks, this imitates what it pushes for an interrupt.
.global syscall_entry
syscall_entry:
    swapgs              // Now gs leads to the entry of this core in user.c.
    movq %rsp, %gs:8
    movq %gs:0, %rsp
    pushq $USER_DATA
    pushq %gs:8
    swapgs
    pushq %r11
    pushq $USER_CODE
    pushq %rcx
    pushq $0
    pushq $SYSCALL_VECTOR

save_registers:
    pushq %rax
    pushq %rbx
    pushq %rcx
    pushq %rdx
    pushq %rsi
    pushq %rdi
    pushq %rbp
    pushq %r8
    pushq %r9
    pushq %r10
    pushq %r11
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15

    cld                 // C code expects this flag to be clear.
    movq %rsp, %rdi     // First argument: the registers on the stack.
    call interrupt_handle

    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %r11
    popq %r10
    popq %r9
    popq %r8
    popq %rbp
    popq %rdi
    popq %rsi
    popq %rdx
    popq %rcx
    popq %rbx
    popq %rax
    addq $16, %rsp      // Skip the number and the error code.
    iretq               // Restores rip, cs, rflags, rsp and ss.
