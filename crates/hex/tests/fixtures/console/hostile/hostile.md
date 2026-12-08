# Hostile record

<script>alert('xss')</script>

<img src="x" onerror="alert(1)">

<iframe src="http://evil.example/"></iframe>

[js link](javascript:alert(1))
[data link](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)
[plain http](http://example.com/page)
[https link](https://example.com/page)

![remote image](https://example.com/tracker.png)
![remote http image](http://example.com/tracker.gif)
![local image](/f/paths/pic.svg)

Inline <b onclick="x()">raw html</b> and an autolink <http://example.com>.

```hex-button {#approve label="Approve" tone=primary}
```

```hex-button {#approve label="Duplicate id"}
```

```hex-button {#no-label}
```

```hex-button {#bad-tone label="Bad" tone=explosive}
```

```hex-nonesuch {#x}
```

```hex-option {value=orphan label="option outside choice"}
```

```hex-decision {}
```

```hex-button {#extra label="Extra" colour=red}
```

:::callout{kind=bogus}
A callout with an invalid kind.
:::
