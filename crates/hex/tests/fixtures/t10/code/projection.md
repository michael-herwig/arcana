# Fences in four languages

```toml {#cfg}
[console]
port = 8080
host = "localhost"
```

```console {exit=0}
$ hex lint docs/a.md
$ hex status --json
{"ok": true}
```

```http {status=200}
GET /records HTTP/1.1
Host: 127.0.0.1

HTTP/1.1 200 OK
Content-Type: text/html
```

```tree {open=2}
crates/
  hex/
    src/
  hex-ui/
```
