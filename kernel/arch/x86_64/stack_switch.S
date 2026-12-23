// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// void arch_stack_switch(void **old, void *new)
//
// Continues on another stack. The caller expects that a function keeps these six
// registers unchanged, so they are saved on the old stack and loaded from the
// new one. The compiler already saves all others itself where needed. The final
// "ret" returns to where the new stack was left.

.section .text

.global arch_stack_switch
arch_stack_switch:
    pushq %rbp
    pushq %rbx
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15

    movq %rsp, (%rdi)
    movq %rsi, %rsp

    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %rbx
    popq %rbp
    ret
