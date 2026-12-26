/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Opening files. */

#ifndef LARIX_FCNTL_H
#define LARIX_FCNTL_H

#define O_RDONLY 0
#define O_WRONLY 1
#define O_RDWR 2
#define O_CREAT 0100
#define O_TRUNC 01000

/* Opens a file and returns its number, or -1. With O_CREAT, a missing file is
   created. With O_TRUNC, a file that is opened for writing starts empty. The
   third argument, the rights of a new file, is ignored. */
int open(const char *path, int flags, ...);

#endif
