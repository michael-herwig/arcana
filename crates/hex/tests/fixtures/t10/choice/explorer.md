# Explorer

::::choice[Which idle wake rung does the console use in v1?]{#idle-rung}
:::option[I1 Stop hook rewake]{value=i1 effort=S door=two-way}
Summary of I1 Stop hook rewake.

- Effect: a Stop hook exits 2 and wakes the session
- Pro: gain of I1 Stop hook rewake.
- Con: cost of I1 Stop hook rewake.

```toml
[console]
idle_rung = "stop_hook"
wait_ms = 1
```

:::

:::option[I2 wait call]{value=i2 recommended=true effort=S door=two-way}
Summary of I2 wait call.

- Effect: the model holds one wait call open
- Pro: gain of I2 wait call.
- Con: cost of I2 wait call.

```toml
[console]
idle_rung = "wait_call"
wait_ms = 2
```

:::

:::option[I3 messaging socket]{value=i3 effort=S door=two-way}
Summary of I3 messaging socket.

- Effect: a socket carries the owner's answer
- Pro: gain of I3 messaging socket.
- Con: cost of I3 messaging socket.

```toml
[console]
idle_rung = "socket"
wait_ms = 3
```

:::

::::
