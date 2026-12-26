/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Waiting for programs that this one has started. */

#ifndef LARIX_SYS_WAIT_H
#define LARIX_SYS_WAIT_H

#include <sys/types.h>

/* Whether the program has ended by itself, and with which result. */
#define WIFEXITED(status) (((status) & 0x7f) == 0)
#define WEXITSTATUS(status) (((status) >> 8) & 0xff)
/* Whether it was ended or has crashed, and the number that Unix has for that. */
#define WIFSIGNALED(status) (((status) & 0x7f) != 0)
#define WTERMSIG(status) ((status) & 0x7f)

/* Waits until a program that this one has started has ended. With -1, it waits
   for the one with the lowest number. Returns its number, or -1. The options are
   ignored. */
pid_t waitpid(pid_t child, int *status, int options);

#endif
