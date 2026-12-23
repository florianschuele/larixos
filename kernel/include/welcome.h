// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_WELCOME_H
#define LARIX_WELCOME_H

#include <stdint.h>

#include "boot.h"

// Shows the logo and the name of the system at the top of the screen. The text
// area starts below. Does nothing if the screen is missing or too small.
void welcome_show(const struct screen *screen);

// Shows how long the system has been running, in the upper right corner. Does
// nothing without the logo and the name.
void welcome_show_uptime(uint64_t seconds);

#endif
