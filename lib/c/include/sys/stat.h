/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Directories. */

#ifndef LARIX_SYS_STAT_H
#define LARIX_SYS_STAT_H

typedef unsigned mode_t;

/* Creates an empty directory. The rights are ignored. */
int mkdir(const char *path, mode_t mode);

#endif
