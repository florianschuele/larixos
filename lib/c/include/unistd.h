/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Files, pipes and the current directory. */

#ifndef LARIX_UNISTD_H
#define LARIX_UNISTD_H

#include <sys/types.h>

#define STDIN_FILENO 0
#define STDOUT_FILENO 1
#define STDERR_FILENO 2

/* Reads up to count bytes. Returns how many there were, 0 at the end, or -1. */
ssize_t read(int file, void *buffer, size_t count);

/* Writes count bytes. Returns how many were written, or -1. */
ssize_t write(int file, const void *buffer, size_t count);

/* Gives up the number of a file. */
int close(int file);

/* Creates a pipe. ends[0] is for reading, ends[1] for writing. */
int pipe(int ends[2]);

/* Removes a file, and a directory that is empty. */
int unlink(const char *path);
int rmdir(const char *path);

int chdir(const char *path);
char *getcwd(char *buffer, size_t size);

_Noreturn void _exit(int result);

#endif
