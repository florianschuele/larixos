// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use std::fmt::{Result, Write};

use crate::{Field, Interface, Kind, Request};

fn rust_type(kind: Kind) -> String {
    match kind {
        Kind::Unsigned(size) => format!("u{}", size * 8),
        Kind::Signed(size) => format!("i{}", size * 8),
        Kind::Bool => "bool".to_string(),
        Kind::Bytes(count) => format!("[u8; {count}]"),
        Kind::Text(count) => format!("protocol::Text<{count}>"),
        Kind::Handle(_) => "Option<larix::Handle>".to_string(),
    }
}

/// "next_key" becomes "NextKey".
fn type_name(name: &str) -> String {
    name.split('_')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect()
}

/// Code that adds a value to a message.
fn put(writer: &str, value: &str, kind: Kind) -> String {
    match kind {
        Kind::Bool => format!("{writer}.put([u8::from({value})]);"),
        Kind::Bytes(_) => format!("{writer}.put({value});"),
        Kind::Text(_) => format!("{writer}.put_text(&{value});"),
        Kind::Handle(rights) => {
            format!("{writer}.put_handle({value}, larix::Rights::from_bits({rights}));")
        }
        _ => format!("{writer}.put({value}.to_le_bytes());"),
    }
}

/// Code that takes a value out of a message.
fn decode(reader: &str, kind: Kind) -> String {
    match kind {
        Kind::Bool => format!("{reader}.take::<1>()[0] != 0"),
        Kind::Bytes(count) => format!("{reader}.take::<{count}>()"),
        Kind::Text(count) => format!("{reader}.take_text::<{count}>()"),
        Kind::Handle(_) => format!("{reader}.take_handle()"),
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

/// What the function of a service returns. If the request can wait, the function
/// returns nothing as long as it has no answer.
fn service_type(request: &Request) -> String {
    if request.waits {
        format!("Option<{}>", reply_type(request))
    } else {
        reply_type(request)
    }
}

/// The name for the result of a function of a service, in the generated code.
fn value_name(request: &Request) -> &'static str {
    if request.reply.is_empty() {
        "()"
    } else {
        "value"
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
        .map(|line| format!("{indent}/// {line}\n"))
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

fn write_module(code: &mut String, interface: &Interface) -> Result {
    let Interface {
        name,
        major,
        minor,
        requests,
    } = interface;
    writeln!(code, "/// The interface `{name}`, version {major}.{minor}.")?;
    writeln!(code, "pub mod {name} {{")?;
    writeln!(code, "    use core::time::Duration;\n")?;
    writeln!(
        code,
        "    use larix::protocol::{{self, CallError, Reader, Writer}};"
    )?;
    writeln!(
        code,
        "    use larix::{{Caller, Channel, Error, Message, Received}};\n"
    )?;
    writeln!(code, "    /// A new major version can change anything.")?;
    writeln!(code, "    pub const MAJOR: u16 = {major};")?;
    writeln!(code, "    /// A new minor version only adds requests.")?;
    writeln!(code, "    pub const MINOR: u16 = {minor};\n")?;

    for request in requests.iter().filter(|request| request.reply.len() > 1) {
        writeln!(code, "    /// What `{}` returns.", request.name)?;
        // A handle is neither copied nor compared.
        if request
            .reply
            .iter()
            .any(|field| matches!(field.kind, Kind::Handle(_)))
        {
            writeln!(code, "    #[derive(Debug)]")?;
        } else {
            writeln!(code, "    #[derive(Clone, Copy, Debug, PartialEq, Eq)]")?;
        }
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

    write_service(code, requests)?;
    code.push_str(SERVE);
    write_answer(code, requests)?;
    code.push_str(CLIENT);
    for request in requests {
        write_client_function(code, request)?;
    }
    writeln!(code, "    }}")?;
    writeln!(code, "}}")
}

/// The functions that a service has to provide.
fn write_service(code: &mut String, requests: &[Request]) -> Result {
    writeln!(
        code,
        "    /// What a service for this interface has to provide."
    )?;
    writeln!(code, "    pub trait Service {{")?;
    for request in requests {
        code.push_str(&comment(request, "        "));
        if request.waits {
            code.push_str(WAITS_COMMENT);
        }
        let arguments = arguments(&request.fields);
        let returns = service_type(request);
        writeln!(
            code,
            "        fn {}(&mut self{arguments}) -> {returns};\n",
            request.name
        )?;
    }
    code.push_str(SERVICE_END);
    Ok(())
}

/// Code that writes a reply with the result of the function of a service.
fn write_reply(code: &mut String, request: &Request) -> Result {
    let indent = "                ";
    writeln!(code, "{indent}reply.put(protocol::OK.to_le_bytes());")?;
    match &request.reply[..] {
        [field] => writeln!(code, "{indent}{}", put("reply", "value", field.kind))?,
        fields => {
            for field in fields {
                let value = format!("value.{}", field.name);
                writeln!(code, "{indent}{}", put("reply", &value, field.kind))?;
            }
        }
    }
    Ok(())
}

/// The function that turns a message into the call of a function of the service.
fn write_answer(code: &mut String, requests: &[Request]) -> Result {
    code.push_str(ANSWER_START);
    for request in requests {
        writeln!(code, "            {} => {{", request.number)?;
        for field in &request.fields {
            let value = decode("request", field.kind);
            writeln!(code, "                let {} = {value};", field.name)?;
        }
        writeln!(code, "                request.finish()?;")?;
        let call = format!("service.{}({})", request.name, names(&request.fields));
        if request.waits {
            writeln!(
                code,
                "                let Some({}) = {call} else {{",
                value_name(request)
            )?;
            writeln!(code, "                    return Ok(false);")?;
            writeln!(code, "                }};")?;
        } else if request.reply.is_empty() {
            writeln!(code, "                {call};")?;
        } else {
            writeln!(code, "                let value = {call};")?;
        }
        write_reply(code, request)?;
        writeln!(code, "            }}")?;
    }
    code.push_str(ANSWER_END);
    Ok(())
}

/// The function of a caller for one request.
fn write_client_function(code: &mut String, request: &Request) -> Result {
    writeln!(code)?;
    code.push_str(&comment(request, "        "));
    let name = &request.name;
    let arguments = arguments(&request.fields);
    let returns = reply_type(request);
    writeln!(
        code,
        "        pub fn {name}(&self{arguments}) -> Result<{returns}, CallError> {{"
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
            "            {}",
            put("request", &field.name, field.kind)
        )?;
    }
    let repeatable = request.repeatable;
    writeln!(code, "            let mut message = Message::new();")?;
    writeln!(
        code,
        "            protocol::call(&self.channel, &mut request, {repeatable}, self.limit, &mut message)?;"
    )?;
    let changes = if request.reply.is_empty() { "" } else { "mut " };
    writeln!(
        code,
        "            let {changes}reply = Reader::reply(&mut message);"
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
    writeln!(code, "        }}")
}

const WAITS_COMMENT: &str = "        ///
        /// Returns `None` as long as there is no answer. The caller then waits, and
        /// this function is called again with the same values whenever something has
        /// happened.
";

const SERVICE_END: &str =
    "        /// Called before each request, with the label of the handle that the caller
        /// has used. A service that gives out handles with labels knows from it who
        /// calls.
        fn caller(&mut self, _label: u64) {}

        /// Called for notifications, which arrive between two requests.
        fn notified(&mut self, _bits: u64) {}

        /// Called each time after the waiting callers were asked again. What the
        /// service has set for them in the meantime can be taken back here.
        fn asked_again(&mut self) {}

        /// Whether the service wants to end. Asked after each message.
        fn stopped(&self) -> bool {
            false
        }

        /// How long the service waits for a message at most. Without a limit, it
        /// waits as long as it takes.
        fn longest_wait(&self) -> Option<core::time::Duration> {
            None
        }

        /// Called when no message has arrived in that time.
        fn nothing_arrived(&mut self) {}
    }

";

/// The loop of a service is the same for every interface.
const SERVE: &str =
    "    /// Answers requests until the service wants to end, or until an error occurs.
    pub fn serve(channel: &Channel, service: &mut impl Service) -> Result<(), Error> {
        let mut message = Message::new();
        // Callers whose request the service could not answer yet, with the labels of
        // their handles and with their requests.
        let mut waiting = [const { None }; protocol::MOST_WAITING];
        while !service.stopped() {
            match channel.receive(&mut message, service.longest_wait()) {
                Err(Error::TimeOver) => service.nothing_arrived(),
                Err(error) => return Err(error),
                Ok(Received::Notification(bits)) => service.notified(bits),
                Ok(Received::Call(caller)) => {
                    let label = message.label();
                    service.caller(label);
                    let mut reply = Writer::new();
                    let free = waiting.iter_mut().find(|place| place.is_none());
                    let handles = protocol::take_handles(&mut message);
                    match (answer(service, message.data(), handles, &mut reply), free) {
                        (Ok(true), _) => {}
                        (Ok(false), Some(place)) => {
                            let request = Writer::copy_of(message.data());
                            *place = Some((caller.keep(), label, request));
                            continue;
                        }
                        (Ok(false), None) => {
                            reply = Writer::new();
                            reply.put(protocol::BUSY.to_le_bytes());
                        }
                        (Err(_), _) => {
                            reply = Writer::new();
                            reply.put(protocol::BAD_MESSAGE.to_le_bytes());
                        }
                    }
                    reply.finish(&mut message)?;
                    protocol::unless_gone(caller.reply(&mut message))?;
                }
            }
            // What has just happened may be what a waiting caller wants. The service
            // gets its request once more.
            for place in &mut waiting {
                let Some((_, label, request)) = place else {
                    continue;
                };
                service.caller(*label);
                let mut reply = Writer::new();
                let handles = Default::default();
                if let Ok(true) = answer(service, request.data(), handles, &mut reply)
                    && let Some((caller, _, _)) = place.take()
                {
                    reply.finish(&mut message)?;
                    protocol::unless_gone(channel.reply_later(caller, &mut message))?;
                }
            }
            service.asked_again();
        }
        Ok(())
    }

    /// Answers one request, for a program that receives its messages by itself. A
    /// request that the service cannot answer yet is refused.
    pub fn answer_call(
        service: &mut impl Service,
        message: &mut Message,
        caller: Caller<'_>,
    ) -> Result<(), Error> {
        service.caller(message.label());
        let mut reply = Writer::new();
        let handles = protocol::take_handles(message);
        match answer(service, message.data(), handles, &mut reply) {
            Ok(true) => {}
            Ok(false) => {
                reply = Writer::new();
                reply.put(protocol::BUSY.to_le_bytes());
            }
            Err(_) => {
                reply = Writer::new();
                reply.put(protocol::BAD_MESSAGE.to_le_bytes());
            }
        }
        reply.finish(message)?;
        protocol::unless_gone(caller.reply(message))
    }

";

const ANSWER_START: &str =
    "    /// Reads a request, lets the service answer it and writes the reply. Returns
    /// false if the service has no answer yet.
    fn answer(
        service: &mut impl Service,
        data: &[u8],
        handles: protocol::Handles,
        reply: &mut Writer,
    ) -> Result<bool, CallError> {
        let mut request = Reader::new(data, handles);
        match u32::from_le_bytes(request.take()) {
            0 => {
                request.finish()?;
                reply.put(protocol::OK.to_le_bytes());
                reply.put(MAJOR.to_le_bytes());
                reply.put(MINOR.to_le_bytes());
            }
";

const ANSWER_END: &str = "            _ => reply.put(protocol::UNKNOWN_REQUEST.to_le_bytes()),
        }
        Ok(true)
    }

";

const CLIENT: &str = "    /// The side of the interface that sends requests.
    #[derive(Debug)]
    pub struct Client {
        channel: Channel,
        limit: Option<Duration>,
    }

    impl Client {
        /// Uses a channel that leads to a service for this interface.
        pub fn new(channel: Channel) -> Client {
            Client {
                channel,
                limit: None,
            }
        }

        /// The same, but no request waits longer than this for its reply.
        pub fn with_limit(channel: Channel, limit: Duration) -> Client {
            Client {
                channel,
                limit: Some(limit),
            }
        }

        /// The channel that the requests go through, for example to give it to
        /// another program.
        pub fn channel(&self) -> &Channel {
            &self.channel
        }

        /// Asks the service for its major and minor version.
        pub fn version(&self) -> Result<(u16, u16), CallError> {
            protocol::version(&self.channel, self.limit)
        }
";

#[cfg(test)]
mod tests {
    use crate::{generate, parse};

    #[test]
    fn generated_code() {
        let text = "interface lamp 2.5\n# Switches it.\nrequest 3 switch repeatable\non: bool\n\
                    level: i16\nreply\nwas_on: bool\nhours: u64\nrequest 4 reset waits";
        let code = generate(&parse(text).unwrap());
        let expected = [
            "pub mod lamp {",
            "pub const MAJOR: u16 = 2;",
            "pub const MINOR: u16 = 5;",
            "pub struct SwitchReply {",
            "pub hours: u64,",
            "/// Switches it.\n        fn switch(&mut self, on: bool, level: i16) -> SwitchReply;",
            "fn reset(&mut self) -> Option<()>;",
            "let Some(()) = service.reset() else {\n                    return Ok(false);",
            "let level = i16::from_le_bytes(request.take());",
            "reply.put([u8::from(value.was_on)]);",
            "pub fn switch(&self, on: bool, level: i16) -> Result<SwitchReply, CallError> {",
            "request.put(3_u32.to_le_bytes());",
            "protocol::call(&self.channel, &mut request, true, self.limit, &mut message)?;",
            "protocol::call(&self.channel, &mut request, false, self.limit, &mut message)?;",
            "Ok(SwitchReply { was_on, hours })",
        ];
        for part in expected {
            assert!(code.contains(part), "missing: {part}\n{code}");
        }
    }
}
