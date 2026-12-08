# Option bodies

::::choice[Which rung does the console use?]{#rung}
:::option[Stop hook]{value=i1 effort=M door=two-way}
A Stop hook wakes the idle session.

- Effect: nothing changes for a session that never idles.
- Pro: no polling.
- Con: blocked on a grim change.

```toml {title="hex.md › console"}
[console]
idle_rung = "stop_hook"
rewake = true
```
:::

:::option[Wait call]{value=i2 recommended=true effort=S door=two-way}
The model holds one wait call open.

- Effect: a session answers within one second of an inbox item.
- Pro: ten of ten wakes.
- Con: a wait past two minutes moves to the background.

```toml {title="hex.md › console"}
[console]
idle_rung = "wait_call"
wait_ms = 120000
```
:::

```hex-option {value=i3 label="Socket"}
```
::::
