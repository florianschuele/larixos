// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use std::fmt::Write;

use crate::{Field, Interface, Kind, Request};

fn rust_type(kind: Kind) -> String {
    match kind {
        Kind::Unsigned(size) => format!("u{}", size * 8),
        Kind::Signed(size) => format!("i{}", size * 8),
        Kind::Bool => "bool".to_string(),
    }
}

/// "next_key" becomes "NextKey".
fn type_name(name: &str) -> String {
    name.split('_')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect()
}

/// Code that turns a value into the bytes of a message.
fn encode(value: &str, kind: Kind) -> String {
    match kind {
        Kind::Bool => format!("[u8::from({value})]"),
        _ => format!("{value}.to_le_bytes()"),
    }
}

/// Code that takes a value out of a message.
fn decode(reader: &str, kind: Kind) -> String {
    match kind {
        Kind::Bool => format!("{reader}.take::<1>()[0] != 0"),
        _ => format!("{}::from_le_bytes({reader}.take())", rust_type(kind)),
    }
}

/// What a request returns: nothing, a single value, or a structure with several.
fn reply_type(request: &Request) -> String {
    match &request.reply[..] {
        [] => "()".to_string(),
        [field] => rust_type(field.kind),
        _ => type_name(&request.name) + "Reply",
    }
}

fn arguments(fields: &[Field]) -> String {
    fields
        .iter()
        .map(|field| format!(", {}: {}", field.name, rust_type(field.kind)))
        .collect()
}

fn names(fields: &[Field]) -> String {
    let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    names.join(", ")
}

fn comment(request: &Request, indent: &str) -> String {
    if request.comment.is_empty() {
        return format!("{indent}/// Request {} of the interface.\n", request.number);
    }
    request
        .comment
        .iter()
        .map(|line| format!("{indent}/// {line}\n").replace("///  ", "/// "))
        .collect()
}

/// Generates a Rust module for both sides of an interface. It needs the library
/// `larix`.
pub fn generate(interface: &Interface) -> String {
    let mut code = String::new();
    // Writing into a string cannot fail.
    let _ = write_module(&mut code, interface);
    code
}

fn write_module(code: &mut String, interface: &Interface) -> std::fmt::Result {
    let Interface {
        name,
        major,
        minor,
        requests,
    } = interface;
    writeln!(code, "/// The interface `{name}`, version {major}.{minor}.")?;
    writeln!(code, "pub mod {name} {{")?;
    writeln!(
        code,
        "    use larix::protocol::{{self, CallError, Reader, Writer}};"
    )?;
    writeln!(
        code,
        "    use larix::{{Channel, Error, Message, Received}};\n"
    )?;
    writeln!(code, "    /// A new major version can change anything.")?;
    writeln!(code, "    pub const MAJOR: u16 = {major};")?;
    writeln!(code, "    /// A new minor version only adds requests.")?;
    writeln!(code, "    pub const MINOR: u16 = {minor};\n")?;

    for request in requests.iter().filter(|request| request.reply.len() > 1) {
        writeln!(code, "    /// What `{}` returns.", request.name)?;
        writeln!(code, "    #[derive(Clone, Copy, Debug, PartialEq, Eq)]")?;
        writeln!(code, "    pub struct {} {{", reply_type(request))?;
        for field in &request.reply {
            writeln!(code, "        #[allow(missing_docs)]")?;
            writeln!(
                code,
                "        pub {}: {},",
                field.name,
                rust_type(field.kind)
            )?;
        }
        writeln!(code, "    }}\n")?;
    }

    writeln!(
        code,
        "    /// What a service for this interface has to provide."
    )?;
    writeln!(code, "    pub trait Service {{")?;
    for request in requests {
        code.push_str(&comment(request, "        "));
        let arguments = arguments(&request.fields);
        let returns = reply_type(request);
        writeln!(
            code,
            "        fn {}(&mut self{arguments}) -> {returns};\n",
            request.name
        )?;
    }
    writeln!(
        code,
        "        /// Called for notifications, which arrive between two requests."
    )?;
    writeln!(code, "        fn notified(&mut self, _bits: u64) {{}}\n")?;
    writeln!(
        code,
        "        /// Whether the service wants to end. Asked after each request."
    )?;
    writeln!(code, "        fn stopped(&self) -> bool {{")?;
    writeln!(code, "            false")?;
    writeln!(code, "        }}")?;
    writeln!(code, "    }}\n")?;

    code.push_str(SERVE);

    writeln!(
        code,
        "    /// Reads a request, lets the service answer it and writes the reply."
    )?;
    writeln!(code, "    fn answer(")?;
    writeln!(code, "        service: &mut impl Service,")?;
    writeln!(code, "        data: &[u8],")?;
    writeln!(code, "        reply: &mut Writer,")?;
    writeln!(code, "    ) -> Result<(), CallError> {{")?;
    writeln!(code, "        let mut request = Reader::new(data);")?;
    writeln!(code, "        match u32::from_le_bytes(request.take()) {{")?;
    writeln!(code, "            0 => {{")?;
    writeln!(code, "                request.finish()?;")?;
    writeln!(
        code,
        "                reply.put(protocol::OK.to_le_bytes());"
    )?;
    writeln!(code, "                reply.put(MAJOR.to_le_bytes());")?;
    writeln!(code, "                reply.put(MINOR.to_le_bytes());")?;
    writeln!(code, "            }}")?;
    for request in requests {
        writeln!(code, "            {} => {{", request.number)?;
        for field in &request.fields {
            let value = decode("request", field.kind);
            writeln!(code, "                let {} = {value};", field.name)?;
        }
        writeln!(code, "                request.finish()?;")?;
        let call = format!("service.{}({})", request.name, names(&request.fields));
        match &request.reply[..] {
            [] => writeln!(code, "                {call};")?,
            _ => writeln!(code, "                let value = {call};")?,
        }
        writeln!(
            code,
            "                reply.put(protocol::OK.to_le_bytes());"
        )?;
        match &request.reply[..] {
            [field] => writeln!(
                code,
                "                reply.put({});",
                encode("value", field.kind)
            )?,
            fields => {
                for field in fields {
                    let value = format!("value.{}", field.name);
                    writeln!(
                        code,
                        "                reply.put({});",
                        encode(&value, field.kind)
                    )?;
                }
            }
        }
        writeln!(code, "            }}")?;
    }
    writeln!(
        code,
        "            _ => reply.put(protocol::UNKNOWN_REQUEST.to_le_bytes()),"
    )?;
    writeln!(code, "        }}")?;
    writeln!(code, "        Ok(())")?;
    writeln!(code, "    }}\n")?;

    code.push_str(CLIENT);
    for request in requests {
        writeln!(code)?;
        code.push_str(&comment(request, "        "));
        let arguments = arguments(&request.fields);
        let returns = reply_type(request);
        writeln!(
            code,
            "        pub fn {}(&self{arguments}) -> Result<{returns}, CallError> {{",
            request.name
        )?;
        writeln!(code, "            let mut request = Writer::new();")?;
        writeln!(
            code,
            "            request.put({}_u32.to_le_bytes());",
            request.number
        )?;
        for field in &request.fields {
            writeln!(
                code,
                "            request.put({});",
                encode(&field.name, field.kind)
            )?;
        }
        writeln!(code, "            let mut message = Message::new();")?;
        writeln!(
            code,
            "            protocol::call(&self.channel, &request, {}, &mut message)?;",
            request.repeatable
        )?;
        let changes = if request.reply.is_empty() { "" } else { "mut " };
        writeln!(
            code,
            "            let {changes}reply = Reader::reply(&message);"
        )?;
        for field in &request.reply {
            writeln!(
                code,
                "            let {} = {};",
                field.name,
                decode("reply", field.kind)
            )?;
        }
        writeln!(code, "            reply.finish()?;")?;
        match &request.reply[..] {
            [] => writeln!(code, "            Ok(())")?,
            [field] => writeln!(code, "            Ok({})", field.name)?,
            fields => writeln!(code, "            Ok({returns} {{ {} }})", names(fields))?,
        }
        writeln!(code, "        }}")?;
    }
    writeln!(code, "    }}")?;
    writeln!(code, "}}")
}

/// The loop of a service is the same for every interface.
const SERVE: &str =
    "    /// Answers requests until the service wants to end, or until an error occurs.
    pub fn serve(channel: &Channel, service: &mut impl Service) -> Result<(), Error> {
        let mut message = Message::new();
        let mut received = channel.receive(&mut message, None)?;
        loop {
            let caller = match received {
                Received::Call(caller) => caller,
                Received::Notification(bits) => {
                    service.notified(bits);
                    received = channel.receive(&mut message, None)?;
                    continue;
                }
            };
            let mut reply = Writer::new();
            if answer(service, message.data(), &mut reply).is_err() {
                reply = Writer::new();
                reply.put(protocol::BAD_MESSAGE.to_le_bytes());
            }
            reply.finish(&mut message)?;
            if service.stopped() {
                return caller.reply(&mut message);
            }
            received = match caller.reply_and_receive(&mut message) {
                // The caller has not waited long enough.
                Err(Error::CallerGone) => channel.receive(&mut message, None)?,
                result => result?,
            };
        }
    }

";

const CLIENT: &str = "    /// The side of the interface that sends requests.
    #[derive(Debug)]
    pub struct Client {
        channel: Channel,
    }

    impl Client {
        /// Uses a channel that leads to a service for this interface.
        pub fn new(channel: Channel) -> Client {
            Client { channel }
        }

        /// Asks the service for its major and minor version.
        pub fn version(&self) -> Result<(u16, u16), CallError> {
            let mut request = Writer::new();
            request.put(0_u32.to_le_bytes());
            let mut message = Message::new();
            protocol::call(&self.channel, &request, true, &mut message)?;
            let mut reply = Reader::reply(&message);
            let major = u16::from_le_bytes(reply.take());
            let minor = u16::from_le_bytes(reply.take());
            reply.finish()?;
            Ok((major, minor))
        }
";

#[cfg(test)]
mod tests {
    use crate::{generate, parse};

    #[test]
    fn generated_code() {
        let text = "interface lamp 2.5\n# Switches it.\nrequest 3 switch repeatable\non: bool\n\
                    level: i16\nreply\nwas_on: bool\nhours: u64\nrequest 4 reset";
        let code = generate(&parse(text).unwrap());
        let expected = [
            "pub mod lamp {",
            "pub const MAJOR: u16 = 2;",
            "pub const MINOR: u16 = 5;",
            "pub struct SwitchReply {",
            "pub hours: u64,",
            "/// Switches it.\n        fn switch(&mut self, on: bool, level: i16) -> SwitchReply;",
            "/// Request 4 of the interface.\n        fn reset(&mut self) -> ();",
            "let level = i16::from_le_bytes(request.take());",
            "reply.put([u8::from(value.was_on)]);",
            "pub fn switch(&self, on: bool, level: i16) -> Result<SwitchReply, CallError> {",
            "request.put(3_u32.to_le_bytes());",
            "protocol::call(&self.channel, &request, true, &mut message)?;",
            "protocol::call(&self.channel, &request, false, &mut message)?;",
            "Ok(SwitchReply { was_on, hours })",
        ];
        for part in expected {
            assert!(code.contains(part), "missing: {part}\n{code}");
        }
    }
}
