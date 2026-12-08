# Previews in two languages

::::choice[Which hook entry?]{#entry}
:::option[JSON entry]{value=j recommended=true}
The entry is JSON.

- Effect: the owner edits settings.json.

```json
{
  "stop_hook_rung": "stop",
  "rewake": true
}
```
:::

:::option[TOML entry]{value=t}
The entry is TOML.

- Effect: the owner edits hex.md.

```toml
[console]
wait_call_rung = "wait"
```
:::
::::
