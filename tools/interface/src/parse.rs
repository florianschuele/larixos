// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use std::fmt;

use crate::{Field, HEADER_SIZE, Interface, Kind, LARGEST_MESSAGE, Request, VERSION_REQUEST};

/// Why a description is wrong, and where.
#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    /// The number of the line, starting with 1.
    pub line: usize,
    /// What is wrong with it.
    pub reason: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}

/// Words that mean something in Rust or in the generated code, and so cannot be names.
const TAKEN_NAMES: [&str; 23] = [
    "as", "caller", "channel", "fn", "for", "if", "in", "let", "loop", "match", "message", "mod",
    "move", "notified", "ref", "reply", "request", "self", "service", "stopped", "type", "value",
    "version",
];

fn is_name(word: &str) -> bool {
    let mut characters = word.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !TAKEN_NAMES.contains(&word)
}

/// The rights of a handle, in the order of their bits in the kernel.
const RIGHTS: [&str; 9] = [
    "read", "write", "execute", "control", "give", "call", "notify", "receive", "address",
];

/// A message carries no more handles than this.
const MOST_HANDLES: usize = 4;

/// "u32" is a number, "bytes 512" is that many bytes, and "handle call" is a handle
/// that allows calling.
fn kind(words: &[&str]) -> Option<Kind> {
    Some(match words {
        ["u8"] => Kind::Unsigned(1),
        ["u16"] => Kind::Unsigned(2),
        ["u32"] => Kind::Unsigned(4),
        ["u64"] => Kind::Unsigned(8),
        ["i8"] => Kind::Signed(1),
        ["i16"] => Kind::Signed(2),
        ["i32"] => Kind::Signed(4),
        ["i64"] => Kind::Signed(8),
        ["bool"] => Kind::Bool,
        ["bytes", count] => Kind::Bytes(count.parse().ok().filter(|&count| count > 0)?),
        ["text", count] => Kind::Text(count.parse().ok().filter(|&count| count > 0)?),
        ["handle", rights @ ..] if !rights.is_empty() => {
            let mut bits = 0;
            for right in rights {
                bits |= 1 << RIGHTS.iter().position(|name| name == right)?;
            }
            Kind::Handle(bits)
        }
        _ => return None,
    })
}

/// "0.1" becomes (0, 1).
fn version(word: &str) -> Option<(u16, u16)> {
    let (major, minor) = word.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

fn size(fields: &[Field]) -> usize {
    HEADER_SIZE + fields.iter().map(|field| field.kind.size()).sum::<usize>()
}

/// Reads a description. Returns the first mistake if there is one.
pub fn parse(text: &str) -> Result<Interface, Error> {
    let mut interface: Option<Interface> = None;
    let mut comment = Vec::new();
    let mut in_reply = false;
    let mut last_line = 0;

    for (index, line) in text.lines().enumerate() {
        last_line = index + 1;
        let fail = |reason: &str| Error {
            line: index + 1,
            reason: reason.to_string(),
        };
        let line = line.trim();
        if let Some(text) = line.strip_prefix('#') {
            comment.push(text.trim().to_string());
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            comment.clear();
            continue;
        }

        if words[0] == "interface" {
            if interface.is_some() {
                return Err(fail("a file describes only one interface"));
            }
            let [_, name, numbers] = words[..] else {
                return Err(fail("expected: interface NAME MAJOR.MINOR"));
            };
            if !is_name(name) {
                return Err(fail("this cannot be the name of an interface"));
            }
            let (major, minor) = version(numbers).ok_or_else(|| fail("this is not a version"))?;
            interface = Some(Interface {
                name: name.to_string(),
                major,
                minor,
                requests: Vec::new(),
            });
            comment.clear();
            continue;
        }
        let Some(interface) = interface.as_mut() else {
            return Err(fail("the first line has to name the interface"));
        };

        match words[..] {
            ["request", number, name, ..] => {
                let marks = &words[3..];
                if marks
                    .iter()
                    .any(|mark| !["repeatable", "waits"].contains(mark))
                {
                    return Err(fail("a request can only be marked as repeatable or waits"));
                }
                let number = number
                    .parse()
                    .ok()
                    .filter(|&number| number != VERSION_REQUEST)
                    .ok_or_else(|| fail("the number of a request is a whole number from 1"))?;
                if !is_name(name) {
                    return Err(fail("this cannot be the name of a request"));
                }
                let taken = |r: &Request| r.number == number || r.name == name;
                if interface.requests.iter().any(taken) {
                    return Err(fail("another request has this number or this name"));
                }
                interface.requests.push(Request {
                    number,
                    name: name.to_string(),
                    repeatable: marks.contains(&"repeatable"),
                    waits: marks.contains(&"waits"),
                    comment: std::mem::take(&mut comment),
                    fields: Vec::new(),
                    reply: Vec::new(),
                });
                in_reply = false;
            }
            ["reply"] => {
                if interface.requests.is_empty() || in_reply {
                    return Err(fail("a reply belongs to a request, and there is only one"));
                }
                in_reply = true;
            }
            [name, ref kind_words @ ..] if name.ends_with(':') && !kind_words.is_empty() => {
                let name = name.trim_end_matches(':');
                let Some(request) = interface.requests.last_mut() else {
                    return Err(fail("a field belongs to a request"));
                };
                if !is_name(name) {
                    return Err(fail("this cannot be the name of a field"));
                }
                let kind = kind(kind_words).ok_or_else(|| fail("this kind of value is unknown"))?;
                let fields = if in_reply {
                    &mut request.reply
                } else {
                    &mut request.fields
                };
                if fields.iter().any(|field| field.name == name) {
                    return Err(fail("another field has this name"));
                }
                fields.push(Field {
                    name: name.to_string(),
                    kind,
                });
                if size(fields) > LARGEST_MESSAGE {
                    return Err(fail("the fields do not fit into one message"));
                }
                let is_handle = |field: &&Field| matches!(field.kind, Kind::Handle(_));
                if fields.iter().filter(is_handle).count() > MOST_HANDLES {
                    return Err(fail("a message carries no more than four handles"));
                }
                // A handle can be sent only once, and is not kept for a caller that
                // waits.
                let sends_handle = request.fields.iter().any(|field| is_handle(&field));
                if sends_handle && (request.repeatable || request.waits) {
                    return Err(fail(
                        "a request with a handle can neither be repeated nor wait",
                    ));
                }
            }
            _ => {
                return Err(fail(
                    "expected a request, a reply or a field such as \"count: u32\"",
                ));
            }
        }
        comment.clear();
    }
    interface.ok_or(Error {
        line: last_line + 1,
        reason: "the file names no interface".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "
        # About the whole file.

        interface keyboard 0.1

        # Returns the next key.
        # Waits if there is none.
        request 1 next_key waits repeatable
            reply
                character: u32
                shift: bool

        request 7 set_lights
            lights: u8
    ";

    #[test]
    fn good_description() {
        let interface = parse(GOOD).unwrap();
        assert_eq!(
            (interface.name.as_str(), interface.major, interface.minor),
            ("keyboard", 0, 1)
        );
        let [next_key, set_lights] = &interface.requests[..] else {
            panic!("expected two requests");
        };
        assert_eq!(
            (next_key.number, next_key.repeatable, next_key.waits),
            (1, true, true)
        );
        assert_eq!(
            next_key.comment,
            ["Returns the next key.", "Waits if there is none."]
        );
        assert!(next_key.fields.is_empty());
        assert_eq!(next_key.reply.len(), 2);
        assert_eq!(next_key.reply[1].kind, Kind::Bool);
        assert_eq!(
            (set_lights.number, set_lights.repeatable, set_lights.waits),
            (7, false, false)
        );
        assert_eq!(set_lights.fields[0].kind, Kind::Unsigned(1));
        assert!(set_lights.reply.is_empty() && set_lights.comment.is_empty());
    }

    fn mistake(text: &str) -> (usize, String) {
        let error = parse(text).unwrap_err();
        (error.line, error.reason)
    }

    #[test]
    fn mistakes() {
        assert_eq!(mistake("").0, 1);
        assert_eq!(mistake("request 1 a").0, 1);
        assert_eq!(mistake("interface a 1").0, 1);
        assert_eq!(mistake("interface A 0.1").0, 1);
        assert_eq!(mistake("interface a 0.1\ninterface b 0.1").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 0 b").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest x b").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 1 type").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b often").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nrequest 1 c").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nrequest 2 b").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: bytes").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: bytes 0").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: bytes 1021").0, 3);
        assert!(parse("interface a 0.1\nrequest 1 b waits\nx: bytes 1020").is_ok());
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: text 0").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: handle").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: handle fly").0, 3);
        assert_eq!(
            mistake("interface a 0.1\nrequest 1 b repeatable\nx: handle call").0,
            3
        );
        assert_eq!(
            mistake("interface a 0.1\nrequest 1 b waits\nx: handle call").0,
            3
        );
        let handles = "x1: handle call\nx2: handle call\nx3: handle call\nx4: handle call\n";
        let many = format!("interface a 0.1\nrequest 1 b\n{handles}x5: handle read");
        assert_eq!(mistake(&many).0, 7);
        let good =
            "interface a 0.1\nrequest 1 b repeatable\nn: text 40\nreply\nh: handle read give";
        let request = &parse(good).unwrap().requests[0];
        assert_eq!(request.fields[0].kind, Kind::Text(40));
        assert_eq!(request.reply[0].kind, Kind::Handle(1 << 0 | 1 << 4));
        assert_eq!(mistake("interface a 0.1\nreply").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nreply\nreply").0, 4);
        assert_eq!(mistake("interface a 0.1\nx: u8").0, 2);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: u7").0, 3);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx: u8\nx: u8").0, 4);
        assert_eq!(mistake("interface a 0.1\nrequest 1 b\nx u8").0, 3);
    }

    #[test]
    fn too_many_fields() {
        let mut text = String::from("interface a 0.1\nrequest 1 b\n");
        for i in 0..(LARGEST_MESSAGE - HEADER_SIZE) / 8 {
            text += &format!("f{i}: u64\n");
        }
        assert!(parse(&text).is_ok());
        text += "last: u64\n";
        assert_eq!(mistake(&text).1, "the fields do not fit into one message");
    }
}
