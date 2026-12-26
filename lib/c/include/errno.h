/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Why the last function has failed. The numbers are those of lib/c/src/errno.rs. */

#ifndef LARIX_ERRNO_H
#define LARIX_ERRNO_H

#define ENOENT 2
#define EIO 5
#define ENOEXEC 8
#define EBADF 9
#define ECHILD 10
#define ENOTDIR 20
#define EISDIR 21
#define EINVAL 22
#define EMFILE 24
#define ERANGE 34
#define ENAMETOOLONG 36

int *__errno_location(void);
#define errno (*__errno_location())

#endif
