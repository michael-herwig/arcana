# ADR: Which rung

## Considered Options

::::choice{#idle-rung label="Which idle wake rung does the console use?"}
:::option{value=i1 label="Stop hook rewritten"}
A Stop hook wakes the session.

- Effect: nothing changes for a session that never idles.
:::

:::option{value=i2 recommended=true label="Wait call rewritten"}
The model holds one wait call open.

- Effect: a session answers within one second of an inbox item.
:::

:::option{value=i3 label="Socket rewritten"}
A socket carries the answer.

- Effect: the owner answers through a socket.
:::
::::
