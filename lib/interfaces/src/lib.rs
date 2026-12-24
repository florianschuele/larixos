// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The code for the messages of all interfaces. Nothing here is written by hand: the
//! build generates one module for each description in the folder `interfaces`.
//!
//! A service implements the trait `Service` of its module and calls `serve`. Other
//! programs use `Client`.

#![no_std]
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/interfaces.rs"));
