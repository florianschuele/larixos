# Interfaces

Each file in this folder describes the messages that a service understands. The build generates the code for both sides from it, so a program never puts a message together by hand.

```text
interface keyboard 0.1

# Returns the next key.
request 1 next_key repeatable waits
    reply
        character: u32
```

- The first line names the interface and its version. A new minor version only adds requests. A new major version can change anything.
- A request has a number, which never changes, and a name.
- `repeatable` marks a request that may be sent again when the service has restarted in the middle of it.
- `waits` marks a request that the service can answer later. Its function in the service returns nothing as long as there is no answer, and is called again whenever the service has received something. The caller waits in the meantime. The function gets the same values each time.
- A field has a name and a kind: `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64`, `bool`, `bytes` with a number, such as `bytes 512`, `text` with the largest number of bytes, such as `text 255`, or `handle` with the rights that the receiver gets, such as `handle call`. A handle can be missing, and a request that sends one can neither be repeated nor wait. The fields after `reply` come back to the caller. All fields of a request together have to fit into one message, which carries 1020 bytes besides the number of the request.
- Lines that start with `#` are comments. Those directly in front of a request become its documentation.
- Indentation is only for the reader.

Every service also answers request 0, which returns its version.

A service whose only work is to answer requests uses the generated loop `serve`. A program that receives its messages by itself, such as the supervisor, hands each request to the generated function `answer_call`.

A service can set something for the callers that wait, and take it back in the function `asked_again`, which runs each time after all of them were asked again. The console answers its waiting readers like this when Ctrl+C is typed.

A service that has to know who calls gives out handles with different labels. The generated code tells it the label of the handle before each request.

The tool is in `tools/interface`, and the generated code is the library `lib/interfaces`. The reasons are in [D20](../docs/decisions/D20-interface-descriptions.md).
