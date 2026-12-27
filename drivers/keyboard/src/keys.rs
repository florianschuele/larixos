// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The keys that have no character of their own. The driver delivers each of them as
//! a character from the range that Unicode leaves to private use, as the
//! description of the interface says.

/// The arrow keys.
pub const UP: char = '\u{e001}';
/// See [`UP`].
pub const DOWN: char = '\u{e002}';
/// See [`UP`].
pub const LEFT: char = '\u{e003}';
/// See [`UP`].
pub const RIGHT: char = '\u{e004}';
/// To the start of the line.
pub const HOME: char = '\u{e005}';
/// To the end of the line.
pub const END: char = '\u{e006}';
/// Removes the character at the position, where backspace removes the one in front
/// of it.
pub const DELETE: char = '\u{e007}';
