// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Entry points for the CPU's exceptions. When an exception occurs, the CPU
// pushes ss, rsp, rflags, cs and rip onto the stack and jumps to one of the
// stubs below. They save the other registers and call exception_report() with
// a pointer to all of them. The order must match struct registers.

.section .text

// Stub number N starts at exception_stubs + 16 * N.
.balign 16
.global exception_stubs
exception_stubs:
.irp number, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31
    .balign 16
    // Only these exceptions also push an error code. For the others, a 0 takes
    // its place, so that the stack always looks the same.
    .if !(\number == 8 || (\number >= 10 && \number <= 14) || \number == 17 || \number == 21 || \number == 29 || \number == 30)
        pushq $0
    .endif
    pushq $\number
    jmp save_registers
.endr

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
    call exception_report
