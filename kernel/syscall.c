// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "syscall.h"

#include <stdint.h>

#include "kprintf.h"
#include "process.h"
#include "thread.h"

static int64_t print(uint64_t address, uint64_t length)
{
    char text[SYSCALL_PRINT_LONGEST];
    if (length > sizeof(text)) {
        return ERROR_TOO_LARGE;
    }
    if (!process_read(process_current(), address, text, length)) {
        return ERROR_BAD_ADDRESS;
    }
    for (uint64_t i = 0; i < length; i++) {
        kprintf("%c", text[i]);
    }
    return 0;
}

int64_t syscall_run(uint64_t number, uint64_t argument_1, uint64_t argument_2)
{
    switch (number) {
    case SYSCALL_EXIT:
        thread_exit();
    case SYSCALL_PRINT:
        return print(argument_1, argument_2);
    case SYSCALL_SLEEP:
        thread_sleep(argument_1);
        return 0;
    default:
        return ERROR_UNKNOWN_CALL;
    }
}
