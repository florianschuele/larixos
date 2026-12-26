/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Starting other programs. The kernel has no fork. */

#ifndef LARIX_SPAWN_H
#define LARIX_SPAWN_H

#include <sys/types.h>

/* Starts the program in a file, with the same input, output and place for errors
   as this one. Returns 0, or the number of an error. The two settings and the
   environment are not supported and have to be null. */
int posix_spawn(pid_t *child, const char *path, const void *actions, const void *attributes,
                char *const arguments[], char *const environment[]);

#endif
