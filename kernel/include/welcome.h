// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_WELCOME_H
#define LARIX_WELCOME_H

#include "boot.h"

// Shows the logo and the name of the system at the top of the screen. The text
// area starts below. Does nothing if the screen is missing or too small.
void welcome_show(const struct screen *screen);

#endif
