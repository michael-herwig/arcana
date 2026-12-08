# Plan: Diagrams in the console

## Status

- State:   planning
- Tier:    low
- Updated: 2026-12-07
- Next:    /hex-plan

---

## Objective

One diagram of each release 1 type, then the blocks that are not drawn. The paragraph below is the one
the morph test edits; the diagrams stay as they are.

Edit marker: untouched.

## Release steps {#release-steps}

The node link of the answer path leads here.

## Diagrams

### Flowchart with links

```mermaid {#pair title="Answer path" desc="The owner's answer reaches the agent through the gate."}
flowchart LR
  accTitle: Answer path
  accDescr: The owner's answer reaches the agent through the gate.
  subgraph console["Console"]
    Q["Decision card"]:::human
  end
  Q -->|answer| G{"Signed?"}
  G -->|yes| A["Agent resumes"]:::agent
  G -.->|no| Q
  %% link Q #release-steps
  %% link A plan_many.md
```

### Activity

```mermaid {#activity title="Release activity" desc="Build and test run in parallel; release waits for both."}
flowchart TD
  accTitle: Release activity
  accDescr: Build and test run in parallel; release waits for both.
  S(["Start"]) --> fork1["fork"]
  fork1 --> B["Build"]
  fork1 --> T["Test"]
  B --> join1["join"]
  T --> join1
  join1 --> R{"All green?"}
  R -->|yes| P["Publish"]
  R -->|no| X(["Stop"])
```

### C4-style containers

```mermaid {#c4 title="Console containers" desc="The agent talks MCP to hex mcp, which serves the page."}
flowchart TB
  accTitle: Console containers
  accDescr: The agent talks MCP to hex mcp, which serves the page.
  dev["Developer [Person]"]:::human
  agent["Coding agent [Software System]"]:::agent
  subgraph hex["hex (single binary)"]
    mcp["hex mcp [Container: Rust]"]
    web["Console page [Container: HTML, SVG]"]
  end
  agent -->|"MCP over stdio"| mcp
  mcp -->|"HTTP and WebSocket"| web
  dev -->|"reads, answers"| web
```

### Sequence

```mermaid {#pairing title="Pairing" desc="The browser pairs once, then every call carries the cookie."}
sequenceDiagram
  accTitle: Pairing
  accDescr: The browser pairs once, then every call carries the cookie.
  autonumber
  participant B as Browser
  participant G as Gate
  B->>G: GET /pair?code
  G-->>B: Set-Cookie
  B->>G: POST /answer
  alt signature valid
    G-->>B: 204
  else invalid
    G-->>B: 403
  end
```

### State

```mermaid {#lifecycle title="Plan step lifecycle" desc="A step waits, runs, and ends done or failed; a failed step can retry."}
stateDiagram-v2
  accTitle: Plan step lifecycle
  accDescr: A step waits, runs, and ends done or failed; a failed step can retry.
  [*] --> pending
  pending --> active: claimed
  active --> done: tests pass
  active --> failed: tests fail
  failed --> active: retry
  done --> [*]
```

### Class

```mermaid {#model title="Record model" desc="A record holds blocks; a decision is one kind of block."}
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

### Entity relationship

```mermaid {#store title="Comment store" desc="A record has many threads; a thread has many comments."}
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```

## Costly diagram

Forty-five stages: over the flowchart budget, so it waits for a press.

```mermaid {#costly title="Release chain" desc="A long chain of release stages."}
flowchart LR
  accTitle: Release chain
  accDescr: A long chain of release stages, too costly to draw without a press.
  s1["Stage 1"] --> s2["Stage 2"]
  s2["Stage 2"] --> s3["Stage 3"]
  s3["Stage 3"] --> s4["Stage 4"]
  s4["Stage 4"] --> s5["Stage 5"]
  s5["Stage 5"] --> s6["Stage 6"]
  s6["Stage 6"] --> s7["Stage 7"]
  s7["Stage 7"] --> s8["Stage 8"]
  s8["Stage 8"] --> s9["Stage 9"]
  s9["Stage 9"] --> s10["Stage 10"]
  s10["Stage 10"] --> s11["Stage 11"]
  s11["Stage 11"] --> s12["Stage 12"]
  s12["Stage 12"] --> s13["Stage 13"]
  s13["Stage 13"] --> s14["Stage 14"]
  s14["Stage 14"] --> s15["Stage 15"]
  s15["Stage 15"] --> s16["Stage 16"]
  s16["Stage 16"] --> s17["Stage 17"]
  s17["Stage 17"] --> s18["Stage 18"]
  s18["Stage 18"] --> s19["Stage 19"]
  s19["Stage 19"] --> s20["Stage 20"]
  s20["Stage 20"] --> s21["Stage 21"]
  s21["Stage 21"] --> s22["Stage 22"]
  s22["Stage 22"] --> s23["Stage 23"]
  s23["Stage 23"] --> s24["Stage 24"]
  s24["Stage 24"] --> s25["Stage 25"]
  s25["Stage 25"] --> s26["Stage 26"]
  s26["Stage 26"] --> s27["Stage 27"]
  s27["Stage 27"] --> s28["Stage 28"]
  s28["Stage 28"] --> s29["Stage 29"]
  s29["Stage 29"] --> s30["Stage 30"]
  s30["Stage 30"] --> s31["Stage 31"]
  s31["Stage 31"] --> s32["Stage 32"]
  s32["Stage 32"] --> s33["Stage 33"]
  s33["Stage 33"] --> s34["Stage 34"]
  s34["Stage 34"] --> s35["Stage 35"]
  s35["Stage 35"] --> s36["Stage 36"]
  s36["Stage 36"] --> s37["Stage 37"]
  s37["Stage 37"] --> s38["Stage 38"]
  s38["Stage 38"] --> s39["Stage 39"]
  s39["Stage 39"] --> s40["Stage 40"]
  s40["Stage 40"] --> s41["Stage 41"]
  s41["Stage 41"] --> s42["Stage 42"]
  s42["Stage 42"] --> s43["Stage 43"]
  s43["Stage 43"] --> s44["Stage 44"]
  s44["Stage 44"] --> s45["Stage 45"]
  s45["Stage 45"] --> s46["Stage 46"]
```

## Failure cases

### A type outside release 1

```mermaid {#unsupported title="Pets"}
pie title Pets
  "Dogs" : 3
  "Cats" : 2
```

### A refusal

```mermaid {#refused title="Themed"}
flowchart TD
  %%{init: {"theme": "dark"}}%%
  A --> B
```

### Over a cap

```mermaid {#over title="Too many nodes"}
flowchart LR
  n1 --> n2
  n2 --> n3
  n3 --> n4
  n4 --> n5
  n5 --> n6
  n6 --> n7
  n7 --> n8
  n8 --> n9
  n9 --> n10
  n10 --> n11
  n11 --> n12
  n12 --> n13
  n13 --> n14
  n14 --> n15
  n15 --> n16
  n16 --> n17
  n17 --> n18
  n18 --> n19
  n19 --> n20
  n20 --> n21
  n21 --> n22
  n22 --> n23
  n23 --> n24
  n24 --> n25
  n25 --> n26
  n26 --> n27
  n27 --> n28
  n28 --> n29
  n29 --> n30
  n30 --> n31
  n31 --> n32
  n32 --> n33
  n33 --> n34
  n34 --> n35
  n35 --> n36
  n36 --> n37
  n37 --> n38
  n38 --> n39
  n39 --> n40
  n40 --> n41
  n41 --> n42
  n42 --> n43
  n43 --> n44
  n44 --> n45
  n45 --> n46
  n46 --> n47
  n47 --> n48
  n48 --> n49
  n49 --> n50
  n50 --> n51
  n51 --> n52
  n52 --> n53
  n53 --> n54
  n54 --> n55
  n55 --> n56
  n56 --> n57
  n57 --> n58
  n58 --> n59
  n59 --> n60
  n60 --> n61
  n61 --> n62
  n62 --> n63
  n63 --> n64
  n64 --> n65
  n65 --> n66
  n66 --> n67
  n67 --> n68
  n68 --> n69
  n69 --> n70
  n70 --> n71
  n71 --> n72
  n72 --> n73
  n73 --> n74
  n74 --> n75
  n75 --> n76
  n76 --> n77
  n77 --> n78
  n78 --> n79
  n79 --> n80
  n80 --> n81
  n81 --> n82
  n82 --> n83
  n83 --> n84
  n84 --> n85
  n85 --> n86
  n86 --> n87
  n87 --> n88
  n88 --> n89
  n89 --> n90
  n90 --> n91
  n91 --> n92
  n92 --> n93
  n93 --> n94
  n94 --> n95
  n95 --> n96
  n96 --> n97
  n97 --> n98
  n98 --> n99
  n99 --> n100
  n100 --> n101
```
