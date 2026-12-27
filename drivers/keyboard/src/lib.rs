// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The parts of the keyboard driver that need no hardware.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod keys;
pub mod scancode;
