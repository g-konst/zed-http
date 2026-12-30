# HTTP Client for Zed

A [Zed](https://zed.dev) extension for `.http` and `.rest` files: syntax
highlighting, and a ▶ button next to each request that sends it and prints the
response in the terminal.

```http
@host = https://httpbin.org

### Get with a variable
GET {{host}}/get?id=42
Accept: application/json

### Post JSON
POST {{host}}/post
Content-Type: application/json

{ "name": "example" }
```

## Installation

1. Install the **HTTP Client** extension from the Zed extensions page.
2. Put the `http-lsp` binary on your `PATH`. The ▶ button runs it as a Zed task,
   and tasks cannot see the copy that the extension downloads for itself.
   Either take it from the
   [releases page](https://github.com/g-konst/zed-http/releases) or build it:

   ```sh
   cargo install --git https://github.com/g-konst/zed-http http-lsp
   ```

The language server is started from the first of these that exists:

1. the path in `lsp.http-lsp.binary.path` in the Zed settings;
2. `http-lsp` on your `PATH`;
3. the latest GitHub release, downloaded automatically.

```json
{
  "lsp": {
    "http-lsp": {
      "binary": { "path": "/path/to/http-lsp" }
    }
  }
}
```

## Usage

Separate requests with `###`, optionally followed by a name. A request is a
`METHOD url` line, then headers, a blank line and the body.

Click ▶ next to a request to run it. The file is read from disk, so save it
first. The same works from a shell, given the line of the request:

```sh
http-lsp run examples/example.http 5
```

The language server also offers a "▶ Run" code lens. It writes responses to the
language server log rather than to the terminal.

### Variables

Use `{{name}}` in the URL, header values and body. Values are looked up in these
places, the later ones taking priority:

1. `.env` next to the `.http` file;
2. `http-client.env.json` next to the `.http` file: the `dev` environment, or the
   first one if there is no `dev`;
3. `@name = value` lines in the file itself.

Values can refer to other variables. Unknown variables are left as they are.

### Not supported

Pre-request and response scripts (`{% %}`), bodies from files (`< ./body.json`),
response redirection (`>> file`), multi-line URLs, and dynamic variables such as
`{{$uuid}}`. The grammar highlights this syntax, but it is not executed.

## Development

| Path         | Contents                                                      |
| ------------ | ------------------------------------------------------------- |
| `extension/` | The Zed extension, compiled to WebAssembly                    |
| `http-lsp/`  | The language server and command-line request runner           |

```sh
cargo test -p http-lsp
cargo install --path http-lsp
```

Then run `zed: install dev extension` in Zed and pick the `extension/` directory.

## License

[MIT](LICENSE). The grammar is
[rest-nvim/tree-sitter-http](https://github.com/rest-nvim/tree-sitter-http).
